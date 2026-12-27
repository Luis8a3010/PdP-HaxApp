import type { TipId } from '../core/tips/compute'

export const MAX_REPLAY_BYTES = 20 * 1024 * 1024

/** Sube con cada cambio en las estadísticas o los consejos: los resúmenes anteriores se recalculan. */
export const SUMMARY_VERSION = 1

export interface PlayerSummary {
  name: string
  team: 1 | 2
  minutes: number
  goals: number
  assists: number
  /** `null` si el mapa no tiene porterías reconocibles. */
  shots: number | null
  passes: number
  losses: number
  saves: number | null
  /** Casos y ocasiones de cada regla de los consejos. */
  checks: Partial<Record<TipId, [cases: number, chances: number]>>
}

export interface MatchSummary {
  red: number
  blue: number
  minutes: number
  partial: boolean
  stadium: string
  /** Jugadores por equipo, de media. */
  size: number
  /** `null` si el mapa no permite calcular estadísticas. */
  players: PlayerSummary[] | null
}

export interface ReplaySummary {
  version: number
  stadium: string
  matches: MatchSummary[]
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

const isCount = (value: unknown) => Number.isFinite(value)

/** Lo mínimo para mostrar el replay en la lista. Puede venir de una versión anterior. */
export function isSummary(value: unknown): value is ReplaySummary {
  const summary = value as ReplaySummary | null
  return typeof summary?.stadium === 'string' && Array.isArray(summary.matches) &&
    summary.matches.every((m) => [m?.red, m?.blue, m?.minutes].every(isCount))
}

/** Resumen de la versión actual, con todo lo que necesita Evolución. */
export function isDetailed(value: unknown): value is ReplaySummary {
  return isSummary(value) && value.version === SUMMARY_VERSION && value.matches.every((m) =>
    typeof m.stadium === 'string' && typeof m.partial === 'boolean' && isCount(m.size) &&
    (m.players === null || (Array.isArray(m.players) && m.players.every(isPlayer))))
}

function isPlayer(p: PlayerSummary | null): boolean {
  return typeof p?.name === 'string' && (p.team === 1 || p.team === 2) &&
    [p.minutes, p.goals, p.assists, p.passes, p.losses].every(isCount) &&
    [p.shots, p.saves].every((v) => v === null || isCount(v)) &&
    typeof p.checks === 'object' && p.checks !== null &&
    Object.values(p.checks).every((c) => Array.isArray(c) && c.length === 2 && c.every(isCount))
}

export interface LibraryApi {
  add(name: string, bytes: Uint8Array, modifiedAt: number): Promise<{ entry: ReplayEntry; duplicate: boolean }>
  list(): Promise<ReplayEntry[]>
  read(id: string): Promise<Uint8Array>
  saveSummary(id: string, summary: ReplaySummary): Promise<void>
}
