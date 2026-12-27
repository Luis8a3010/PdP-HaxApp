import { useCallback, useEffect, useRef, useState } from 'react'
import { MAX_REPLAY_BYTES, type ReplayEntry } from '../shared/library'
import { analyze } from './analyze'

export interface ImportState { done: number; total: number }

/** Devuelve un aviso si el replay ya estaba guardado. */
async function importFile(file: File): Promise<string | null> {
  if (file.size > MAX_REPLAY_BYTES) throw new Error(`No se pudo leer ${file.name}: supera los 20 MB`)
  const bytes = new Uint8Array(await file.arrayBuffer())
  // Se analiza antes de guardar: un archivo ilegible nunca entra en la biblioteca.
  const { summary } = await analyze({ bytes, only: 'summary' }).catch((error: Error) => {
    throw new Error(`No se pudo leer ${file.name}: ${error.message}`)
  })
  try {
    const { entry, duplicate } = await window.api.add(file.name, bytes, file.lastModified)
    await window.api.saveSummary(entry.id, summary)
    return duplicate ? `${file.name} ya estaba como ${entry.name}` : null
  } catch {
    throw new Error(`No se pudo guardar ${file.name}. Comprueba el espacio libre en el disco.`)
  }
}

export function useLibrary() {
  const [entries, setEntries] = useState<ReplayEntry[] | null>(null)
  const [importing, setImporting] = useState<ImportState | null>(null)
  const [errors, setErrors] = useState<string[]>([])
  const [notes, setNotes] = useState<string[]>([])
  const queue = useRef<Promise<void>>(Promise.resolve())

  const refresh = useCallback(async () => {
    try {
      const list = await window.api.list()
      setEntries(list.sort((a, b) => b.recordedAt.localeCompare(a.recordedAt)))
    } catch {
      setEntries((current) => current ?? [])
      setErrors(['No se pudo abrir la biblioteca.'])
    }
  }, [])

  useEffect(() => { void refresh() }, [refresh])

  const importFiles = useCallback((files: File[]) => {
    if (files.length === 0) return
    setErrors([])
    setNotes([])
    setImporting((s) => ({ done: s?.done ?? 0, total: (s?.total ?? 0) + files.length }))
    // De uno en uno: cada análisis usa bastante memoria.
    for (const file of files) {
      queue.current = queue.current.then(async () => {
        try {
          const note = await importFile(file)
          if (note) setNotes((list) => [...list, note])
          await refresh()
        } catch (error) {
          const message = error instanceof Error ? error.message : `No se pudo leer ${file.name}`
          setErrors((list) => [...list, message])
        }
        setImporting((s) => (s && s.done + 1 < s.total ? { ...s, done: s.done + 1 } : null))
      })
    }
  }, [refresh])

  return { entries, importing, errors, notes, importFiles, refresh, dismissErrors: () => setErrors([]), dismissNotes: () => setNotes([]) }
}
