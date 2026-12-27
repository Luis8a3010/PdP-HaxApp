import type { ReplayData } from '../core/replay/types'
import type { ReplaySummary } from '../shared/library'
import type { WorkerReply, WorkerRequest } from './replay.worker'

export interface Analysis { data?: ReplayData; summary: ReplaySummary }

/** Analiza un replay en segundo plano. Al abortar se detiene y nunca responde. */
export function analyze(
  request: WorkerRequest, opts: { signal?: AbortSignal; onProgress?(ratio: number): void } = {}
): Promise<Analysis> {
  return new Promise((resolve, reject) => {
    if (opts.signal?.aborted) return
    const worker = new Worker(new URL('./replay.worker.ts', import.meta.url), { type: 'module' })
    let settled = false
    const settle = (finish?: () => void) => {
      if (settled) return
      settled = true
      worker.terminate()
      finish?.()
    }
    opts.signal?.addEventListener('abort', () => settle(), { once: true })
    worker.onmessage = ({ data: reply }: MessageEvent<WorkerReply>) => {
      if (settled) return
      if (reply.type === 'progress') opts.onProgress?.(reply.ratio)
      else if (reply.type === 'done') settle(() => resolve({ data: reply.data, summary: reply.summary }))
      else settle(() => reject(new Error(reply.message)))
    }
    worker.onerror = (event) => {
      event.preventDefault()
      settle(() => reject(new Error('El análisis se interrumpió')))
    }
    worker.postMessage(request)
  })
}
