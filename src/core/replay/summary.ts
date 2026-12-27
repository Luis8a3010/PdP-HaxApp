import type { ReplaySummary } from '../../shared/library'
import { FPS, type Match, type ReplayData } from './types'

/** Minutos jugados, sin pausas. */
export function matchMinutes(match: Pick<Match, 'activeFrames'>): number {
  return match.activeFrames / (FPS * 60)
}

/** Quita los calentamientos: menos de un minuto y sin goles. */
export function withoutWarmups(matches: Match[]): Match[] {
  const played = matches.filter((m) => matchMinutes(m) >= 1 || m.red + m.blue > 0)
  return played.length > 0 ? played : matches
}

export function longestMatch(matches: Match[]): number {
  let best = 0
  matches.forEach((m, i) => { if (matchMinutes(m) > matchMinutes(matches[best]!)) best = i })
  return best
}

export function summarize(data: ReplayData): ReplaySummary {
  const matches = withoutWarmups(data.matches)
  return {
    stadium: matches[longestMatch(matches)]?.stadium.name ?? '',
    matches: matches.map((m) => ({ red: m.red, blue: m.blue, minutes: Math.round(matchMinutes(m) * 10) / 10 }))
  }
}
