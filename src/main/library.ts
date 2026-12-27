import { createHash } from 'node:crypto'
import { mkdir, readdir, readFile, rename, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { isDetailed, isSummary, MAX_REPLAY_BYTES, type LibraryApi, type ReplayEntry } from '../shared/library'

const NAME_DATE = /(\d{4})-(\d{2})-(\d{2})-(\d{2})h(\d{2})m/
const ID = /^[0-9a-f]{64}$/

function recordedAt(name: string, modifiedAt: number): string {
  const [, year, month, day, hour, minute] = (NAME_DATE.exec(name) ?? []).map(Number)
  const date = year ? new Date(year, month! - 1, day, hour, minute) : new Date(modifiedAt)
  return (Number.isNaN(date.getTime()) ? new Date() : date).toISOString()
}

function isEntry(value: unknown): value is ReplayEntry {
  const entry = value as ReplayEntry | null
  return typeof entry?.id === 'string' && ID.test(entry.id) && typeof entry.name === 'string'
}

export function createLibrary(dir: string): LibraryApi {
  const replays = join(dir, 'replays')
  const index = join(dir, 'index.json')
  let entries: ReplayEntry[] | null = null
  // Las operaciones van en cola para que dos importaciones no se pisen el índice.
  let queue: Promise<unknown> = Promise.resolve()

  function exclusive<T>(task: () => Promise<T>): Promise<T> {
    const result = queue.then(task)
    queue = result.catch(() => undefined)
    return result
  }

  function fileOf(id: string): string {
    if (!ID.test(id)) throw new Error('Identificador de replay no válido')
    return join(replays, `${id}.hbr2`)
  }

  async function load(): Promise<ReplayEntry[]> {
    if (entries) return entries
    await mkdir(replays, { recursive: true })
    let raw: string
    try {
      raw = await readFile(index, 'utf8')
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error
      return (entries = await rebuild())
    }
    try {
      const parsed: unknown = JSON.parse(raw)
      if (!Array.isArray(parsed)) throw new Error('El índice no es una lista')
      entries = parsed.filter(isEntry).map((e) => ({
        ...e,
        recordedAt: e.recordedAt ?? e.addedAt,
        summary: isSummary(e.summary) ? e.summary : null
      }))
    } catch {
      await rename(index, `${index}.bak`)
      entries = await rebuild()
      await save(entries)
    }
    return entries
  }

  async function rebuild(): Promise<ReplayEntry[]> {
    const found: ReplayEntry[] = []
    for (const file of await readdir(replays)) {
      const id = file.replace(/\.hbr2$/, '')
      if (!ID.test(id)) continue
      const { mtime } = await stat(join(replays, file))
      found.push({ id, name: `Replay ${id.slice(0, 8)}`, addedAt: mtime.toISOString(), recordedAt: mtime.toISOString(), summary: null })
    }
    return found
  }

  async function save(next: ReplayEntry[]): Promise<void> {
    await replace(index, JSON.stringify(next, null, 2))
    entries = next
  }

  return {
    add: (name, bytes, modifiedAt) => exclusive(async () => {
      if (bytes.byteLength > MAX_REPLAY_BYTES) throw new Error('El archivo supera los 20 MB')
      const id = createHash('sha256').update(bytes).digest('hex')
      const current = await load()
      const existing = current.find((e) => e.id === id)
      if (existing) return { entry: existing, duplicate: true }
      const entry: ReplayEntry = {
        id, name: name.replace(/\.hbr2$/i, ''), addedAt: new Date().toISOString(),
        recordedAt: recordedAt(name, modifiedAt), summary: null
      }
      await replace(fileOf(id), bytes)
      await save([...current, entry])
      return { entry, duplicate: false }
    }),

    list: () => exclusive(async () => [...(await load())]),

    read: async (id) => new Uint8Array(await readFile(fileOf(id))),

    saveSummary: (id, summary) => exclusive(async () => {
      fileOf(id)
      if (!isDetailed(summary)) throw new Error('Resumen de replay no válido')
      await save((await load()).map((e) => (e.id === id ? { ...e, summary } : e)))
    })
  }
}

/** Escribe en un temporal y renombra, para no dejar archivos a medias. */
async function replace(path: string, content: string | Uint8Array): Promise<void> {
  await writeFile(`${path}.tmp`, content)
  await rename(`${path}.tmp`, path)
}
