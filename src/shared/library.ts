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
  summary: ReplaySummary | null
}

export interface LibraryApi {
  add(name: string, bytes: Uint8Array): Promise<{ entry: ReplayEntry; duplicate: boolean }>
  list(): Promise<ReplayEntry[]>
  read(id: string): Promise<Uint8Array>
  saveSummary(id: string, summary: ReplaySummary): Promise<void>
}
