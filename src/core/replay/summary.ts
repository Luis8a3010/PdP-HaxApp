import { SUMMARY_VERSION, type MatchSummary, type PlayerSummary, type ReplaySummary } from '../../shared/library'
import { computeStats } from '../stats/compute'
import { averageTeamSize, computeTips } from '../tips/compute'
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
    version: SUMMARY_VERSION,
    stadium: matches[longestMatch(matches)]?.stadium.name ?? '',
    matches: matches.map((match) => summarizeMatch(data, match))
  }
}

function summarizeMatch(data: ReplayData, match: Match): MatchSummary {
  const stats = computeStats(data, match)
  return {
    red: match.red, blue: match.blue, minutes: Math.round(matchMinutes(match) * 10) / 10,
    partial: match.partial, stadium: match.stadium.name, size: Math.max(1, Math.round(averageTeamSize(data, match))),
    players: !stats.available ? null : stats.players.flatMap((p, i): PlayerSummary[] => {
      if (p.minutes === 0) return []
      const { name, team, minutes, goals, assists, shots, passes, losses, saves } = p
      const { checks } = computeTips(data, match, stats, i)
      return [{
        name, team, minutes, goals, assists, shots, passes, losses, saves,
        checks: Object.fromEntries(checks.map((c) => [c.id, [c.cases, c.chances]]))
      }]
    })
  }
}
