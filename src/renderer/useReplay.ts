import { useEffect, useState } from 'react'
import type { ReplayData } from '../core/replay/types'
import { analyze } from './analyze'

export interface ReplayState {
  status: 'idle' | 'loading' | 'ready' | 'error'
  progress: number
  data?: ReplayData
  error?: string
}

export function useReplay(id: string | null): ReplayState {
  const [state, setState] = useState<ReplayState & { id: string | null }>({ id, status: 'loading', progress: 0 })

  useEffect(() => {
    if (!id) return
    const controller = new AbortController()
    const { signal } = controller
    const update = (next: ReplayState) => { if (!signal.aborted) setState({ id, ...next }) }

    async function load(replayId: string): Promise<void> {
      update({ status: 'loading', progress: 0 })
      try {
        const bytes = await window.api.read(replayId).catch(() => {
          throw new Error('No se encontró el archivo guardado. Vuelve a importarlo.')
        })
        const { data, summary } = await analyze({ bytes }, {
          signal, onProgress: (progress) => update({ status: 'loading', progress })
        })
        update({ status: 'ready', progress: 1, data })
        // Si no se puede guardar el resumen, la partida se ve igual.
        await window.api.saveSummary(replayId, summary).catch(() => undefined)
      } catch (error) {
        update({ status: 'error', progress: 0, error: error instanceof Error ? error.message : String(error) })
      }
    }
    void load(id)
    return () => controller.abort()
  }, [id])

  if (!id) return { status: 'idle', progress: 0 }
  // Tras cambiar de replay, nunca se muestran los datos del anterior.
  return state.id === id ? state : { status: 'loading', progress: 0 }
}
