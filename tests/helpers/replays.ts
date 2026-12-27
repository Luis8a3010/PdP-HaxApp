import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

// Los replays reales no se suben al repo: contienen nicks y chat de otras personas.
const dir = process.env.REPLAYS_DIR ?? 'replays-local'

export function realReplay(name: string): Uint8Array | null {
  const path = join(dir, name)
  return existsSync(path) ? new Uint8Array(readFileSync(path)) : null
}
