import { useCallback, useEffect, useRef, useState } from 'react'
import { MAX_REPLAY_BYTES, type ReplayEntry } from '../shared/library'
import { analyze } from './analyze'

export interface ImportState { done: number; total: number }

async function importFile(file: File): Promise<void> {
  if (file.size > MAX_REPLAY_BYTES) throw new Error('supera los 20 MB')
  const bytes = new Uint8Array(await file.arrayBuffer())
  // Se analiza antes de guardar: un archivo ilegible nunca entra en la biblioteca.
  const { summary } = await analyze({ bytes, only: 'summary' })
  const { entry } = await window.api.add(file.name, bytes)
  await window.api.saveSummary(entry.id, summary)
}

export function useLibrary() {
  const [entries, setEntries] = useState<ReplayEntry[] | null>(null)
  const [importing, setImporting] = useState<ImportState | null>(null)
  const [errors, setErrors] = useState<string[]>([])
  const queue = useRef<Promise<void>>(Promise.resolve())

  const refresh = useCallback(async () => {
    try {
      const list = await window.api.list()
      setEntries(list.sort((a, b) => b.name.localeCompare(a.name, 'es', { numeric: true })))
    } catch {
      setEntries((current) => current ?? [])
      setErrors(['No se pudo abrir la biblioteca.'])
    }
  }, [])

  useEffect(() => { void refresh() }, [refresh])

  const importFiles = useCallback((files: File[]) => {
    if (files.length === 0) return
    setErrors([])
    setImporting((s) => ({ done: s?.done ?? 0, total: (s?.total ?? 0) + files.length }))
    // De uno en uno: cada análisis usa bastante memoria.
    for (const file of files) {
      queue.current = queue.current.then(async () => {
        try {
          await importFile(file)
          await refresh()
        } catch (error) {
          const reason = error instanceof Error ? error.message : String(error)
          setErrors((list) => [...list, `No se pudo leer ${file.name}: ${reason}`])
        }
        setImporting((s) => (s && s.done + 1 < s.total ? { ...s, done: s.done + 1 } : null))
      })
    }
  }, [refresh])

  return { entries, importing, errors, importFiles, refresh, dismissErrors: () => setErrors([]) }
}
