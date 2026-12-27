import { isDetailed, type MatchSummary, type PlayerSummary, type ReplayEntry } from '../../shared/library'
import type { TipId } from '../tips/compute'

export const EVOLUTION_RULES = {
  /** Con menos minutos, las cifras por cada 10 minutos se disparan. */
  minMinutes: 3,
  minMatches: 5,
  /** Valor crítico de una normal para un 95 % de confianza. */
  confidence: 1.96
}

export const METRICS = ['goals', 'assists', 'shots', 'passes', 'losses', 'saves'] as const
export type Metric = (typeof METRICS)[number]
export type Checks = PlayerSummary['checks']

export interface MyMatch {
  entryId: string
  /** Posición de la partida en su replay. */
  match: number
  date: string
  stadium: string
  size: number
  partial: boolean
  minutes: number
  /** Goles de mi equipo y del rival, según dónde jugué más tiempo. */
  score: { own: number; rival: number }
  /** Por cada 10 minutos jugados. `null` si el mapa no permite calcularlo. */
  values: Record<Metric, number | null>
  checks: Checks
}

export interface Mode { key: string; stadium: string; size: number; count: number }

export const sameNick = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()

/** Partidas del usuario, de la más antigua a la más reciente. */
export function myMatches(entries: ReplayEntry[], nicks: string[]): MyMatch[] {
  return entries.flatMap((entry) => {
    const { summary } = entry
    if (!isDetailed(summary)) return []
    return summary.matches.flatMap((match, i) => {
      const mine = (match.players ?? []).filter((p) => p.minutes > 0 && nicks.some((nick) => sameNick(nick, p.name)))
      const minutes = mine.reduce((sum, p) => sum + p.minutes, 0)
      // Dos filas del mismo equipo son dos personas, y no se sabe cuál es el usuario.
      const ambiguous = new Set(mine.map((p) => p.team)).size < mine.length
      if (ambiguous || minutes < EVOLUTION_RULES.minMinutes) return []
      return [{ entryId: entry.id, match: i, date: entry.recordedAt, ...describe(match, mine, minutes) }]
    })
  }).sort((a, b) => a.date.localeCompare(b.date) || a.entryId.localeCompare(b.entryId) || a.match - b.match)
}

function describe(match: MatchSummary, mine: PlayerSummary[], minutes: number) {
  const { stadium, size, partial, red, blue } = match
  const team = mine.reduce((a, b) => (b.minutes > a.minutes ? b : a)).team
  const rate = (metric: Metric) =>
    mine.some((p) => p[metric] === null) ? null : (mine.reduce((sum, p) => sum + p[metric]!, 0) / minutes) * 10
  return {
    stadium, size, partial, minutes,
    score: team === 1 ? { own: red, rival: blue } : { own: blue, rival: red },
    values: Object.fromEntries(METRICS.map((metric) => [metric, rate(metric)])) as Record<Metric, number | null>,
    checks: totalChecks(mine)
  }
}

export function totalChecks(list: { checks: Checks }[]): Checks {
  const total: Checks = {}
  for (const { checks } of list) {
    for (const [id, [cases, chances]] of Object.entries(checks) as [TipId, [number, number]][]) {
      const [a, b] = total[id] ?? [0, 0]
      total[id] = [a + cases, b + chances]
    }
  }
  return total
}

/** Mapas y tamaños de equipo jugados, el más frecuente primero. */
export function modesOf(matches: MyMatch[]): Mode[] {
  const modes = new Map<string, Mode>()
  for (const { stadium, size } of matches) {
    const key = `${size}:${stadium}`
    const mode = modes.get(key) ?? { key, stadium, size, count: 0 }
    mode.count++
    modes.set(key, mode)
  }
  return [...modes.values()].sort((a, b) => b.count - a.count)
}

/** Prueba de Mann-Kendall. `null` si hay muy pocas partidas para afirmar nada. */
export function trend(values: number[]): 'up' | 'down' | 'flat' | null {
  const n = values.length
  if (n < EVOLUTION_RULES.minMatches) return null
  let s = 0
  for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) s += Math.sign(values[j]! - values[i]!)
  const ties = new Map<number, number>()
  for (const value of values) ties.set(value, (ties.get(value) ?? 0) + 1)
  const spread = (k: number) => k * (k - 1) * (2 * k + 5)
  const variance = (spread(n) - [...ties.values()].reduce((sum, k) => sum + spread(k), 0)) / 18
  if (variance <= 0) return 'flat'
  const z = (Math.abs(s) - 1) / Math.sqrt(variance)
  if (z < EVOLUTION_RULES.confidence) return 'flat'
  return s > 0 ? 'up' : 'down'
}
