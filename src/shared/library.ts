export interface ReplaySummary {
  stadium: string
  minutes: number
  matches: { red: number; blue: number }[]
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
