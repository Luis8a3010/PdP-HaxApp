export const MAX_REPLAY_BYTES = 20 * 1024 * 1024

export interface ReplaySummary {
  stadium: string
  matches: { red: number; blue: number; minutes: number }[]
}

export interface ReplayEntry {
  /** SHA-256 del contenido. */
  id: string
  name: string
  addedAt: string
  /** Cuándo se grabó: según el nombre del replay o, si no, la fecha del archivo. */
  recordedAt: string
  summary: ReplaySummary | null
}

export function isSummary(value: unknown): value is ReplaySummary {
  const summary = value as ReplaySummary | null
  return typeof summary?.stadium === 'string' && Array.isArray(summary.matches) &&
    summary.matches.every((m) => [m?.red, m?.blue, m?.minutes].every(Number.isFinite))
}

export interface LibraryApi {
  add(name: string, bytes: Uint8Array, modifiedAt: number): Promise<{ entry: ReplayEntry; duplicate: boolean }>
  list(): Promise<ReplayEntry[]>
  read(id: string): Promise<Uint8Array>
  saveSummary(id: string, summary: ReplaySummary): Promise<void>
}
