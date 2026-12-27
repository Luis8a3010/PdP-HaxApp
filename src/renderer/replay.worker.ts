import { extractReplay } from '../core/replay/extract'
import { summarize } from '../core/replay/summary'
import type { ReplayData } from '../core/replay/types'
import type { ReplaySummary } from '../shared/library'

export interface WorkerRequest { bytes: Uint8Array; only?: 'summary' }
export type WorkerReply =
  | { type: 'progress'; ratio: number }
  | { type: 'done'; data?: ReplayData; summary: ReplaySummary }
  | { type: 'error'; message: string }

const reply = (message: WorkerReply, transfer: Transferable[] = []) => self.postMessage(message, { transfer })

self.onmessage = ({ data: request }: MessageEvent<WorkerRequest>) => {
  try {
    const data = extractReplay(request.bytes, { onProgress: (ratio) => reply({ type: 'progress', ratio }) })
    const summary = summarize(data)
    if (request.only === 'summary') return reply({ type: 'done', summary })
    // Se transfieren los arrays para no copiar decenas de megas.
    const buffers = [
      data.clock, data.paused, data.playing,
      ...data.players.flatMap((p) => [p.pos, p.radius, p.team, p.kicking]),
      ...data.matches.map((m) => m.discs)
    ].map((array) => array.buffer)
    reply({ type: 'done', data, summary }, buffers)
  } catch (error) {
    reply({ type: 'error', message: error instanceof Error ? error.message : String(error) })
  }
}
