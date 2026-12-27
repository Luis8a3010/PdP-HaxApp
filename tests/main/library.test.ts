import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { createLibrary } from '../../src/main/library'
import { isDetailed, MAX_REPLAY_BYTES, SUMMARY_VERSION, type ReplaySummary } from '../../src/shared/library'

let dir: string
const bytes = (...values: number[]) => new Uint8Array(values)

beforeEach(() => { dir = mkdtempSync(join(tmpdir(), 'biblioteca-')) })
afterEach(() => rmSync(dir, { recursive: true, force: true }))

it('guarda un replay y lo devuelve igual', async () => {
  const library = createLibrary(dir)
  const { entry, duplicate } = await library.add('final.hbr2', bytes(1, 2, 3), 0)
  expect(duplicate).toBe(false)
  expect(entry).toMatchObject({ name: 'final', summary: null })
  expect([...(await library.read(entry.id))]).toEqual([1, 2, 3])
})

it('no duplica el mismo contenido con otro nombre', async () => {
  const library = createLibrary(dir)
  await library.add('a.hbr2', bytes(1), 0)
  const second = await library.add('b.hbr2', bytes(1), 0)
  expect(second.duplicate).toBe(true)
  expect(second.entry.name).toBe('a')
  expect(await library.list()).toHaveLength(1)
})

it('conserva las dos entradas de importaciones simultáneas', async () => {
  const library = createLibrary(dir)
  await Promise.all([library.add('a.hbr2', bytes(1), 0), library.add('b.hbr2', bytes(2), 0)])
  expect(await createLibrary(dir).list()).toHaveLength(2)
})

it('recuerda el resumen al volver a abrir', async () => {
  const library = createLibrary(dir)
  const { entry } = await library.add('a.hbr2', bytes(1), 0)
  const summary: ReplaySummary = {
    version: SUMMARY_VERSION, stadium: 'Classic',
    matches: [{ red: 1, blue: 0, minutes: 5, partial: false, stadium: 'Classic', size: 1, players: null }]
  }
  await library.saveSummary(entry.id, summary)
  expect((await createLibrary(dir).list())[0]!.summary).toEqual(summary)
})

it('rechaza archivos demasiado grandes', async () => {
  const library = createLibrary(dir)
  await expect(library.add('a.hbr2', new Uint8Array(MAX_REPLAY_BYTES + 1), 0)).rejects.toThrow('20 MB')
  expect(await library.list()).toEqual([])
})

it('rechaza identificadores que no son un hash', async () => {
  const library = createLibrary(dir)
  for (const id of ['../x', '', 'A'.repeat(64)]) {
    await expect(library.read(id)).rejects.toThrow('Identificador')
  }
})

it('reconstruye la lista si el índice está dañado', async () => {
  const { entry } = await createLibrary(dir).add('a.hbr2', bytes(1), 0)
  writeFileSync(join(dir, 'index.json'), '{ roto')
  const list = await createLibrary(dir).list()
  expect(list.map((e) => e.id)).toEqual([entry.id])
  expect(readFileSync(join(dir, 'index.json.bak'), 'utf8')).toBe('{ roto')
  expect(existsSync(join(dir, 'index.json'))).toBe(true)
})

it('toma la fecha del nombre del replay o, si no la hay, la del archivo', async () => {
  const library = createLibrary(dir)
  const modified = new Date(2026, 4, 26, 20, 15).getTime()
  const named = await library.add('HBReplay-2026-05-02-21h32m.hbr2', bytes(1), modified)
  const custom = await library.add('Ecuador vs Peru.hbr2', bytes(2), modified)
  expect(named.entry.recordedAt).toBe(new Date(2026, 4, 2, 21, 32).toISOString())
  expect(custom.entry.recordedAt).toBe(new Date(modified).toISOString())
})

it('descarta un resumen dañado en vez de romper la app', async () => {
  const { entry } = await createLibrary(dir).add('a.hbr2', bytes(1), 0)
  writeFileSync(join(dir, 'index.json'), JSON.stringify([{ ...entry, summary: {} }]))
  expect((await createLibrary(dir).list())[0]).toEqual(entry)
})

it('no guarda un resumen con otro formato', async () => {
  const library = createLibrary(dir)
  const { entry } = await library.add('a.hbr2', bytes(1), 0)
  await expect(library.saveSummary(entry.id, {} as never)).rejects.toThrow('Resumen')
})

it('conserva un resumen de otra versión para poder mostrarlo mientras se actualiza', async () => {
  const { entry } = await createLibrary(dir).add('a.hbr2', bytes(1), 0)
  const old = { stadium: 'Classic', matches: [{ red: 1, blue: 0, minutes: 5 }] }
  writeFileSync(join(dir, 'index.json'), JSON.stringify([{ ...entry, summary: old }]))
  const [read] = await createLibrary(dir).list()
  expect(read!.summary).toEqual(old)
  expect(isDetailed(read!.summary)).toBe(false)
})
