import { DISC_STRIDE, FPS, type Match, type ReplayData, type TeamId } from '../replay/types'
import type { MatchStats, StatEvent } from '../stats/compute'

type Stats = Extract<MatchStats, { available: true }>

/**
 * Umbrales de todos los consejos. Las distancias van en unidades del mapa; un jugador mide 30.
 * `minShare` es la proporción mínima de casos: deja fuera a unos tres de cada cuatro jugadores
 * de los replays de referencia, para no aconsejar a alguien por hacer lo mismo que todos.
 */
export const TIP_RULES = {
  /** Casos que hacen falta para dar un consejo. */
  minCases: 3,
  maxTips: 3,
  /** Un gol en contra este tiempo después relaciona el caso con el gol. */
  concededFrames: 5 * FPS,
  /** `margin`: cuánto más lejos que el balón, como parte del largo del campo. */
  ahead: { minShare: 0.65, maxTeam: 6, margin: 1 / 15 },
  /** `zone`: parte del campo, desde la portería propia, que se considera cerca. */
  dangerousLoss: { minShare: 0.25, zone: 1 / 3, frames: 5 * FPS },
  /** `covered`: parte de la portería tapada, vista desde el balón. */
  blockedShot: { minShare: 0.2, covered: 0.6 },
  /** `marking`: distancia a la que se considera que alguien cubre a un rival. */
  crowding: { minShare: 0.05, distance: 80, marking: 120, zone: 1 / 3, frames: FPS },
  freeTeammate: { minShare: 0.35, space: 150, lane: 80, near: 100, far: 600 }
}

export type TipId = 'ahead' | 'dangerousLoss' | 'blockedShot' | 'crowding' | 'freeTeammate'

export interface Check {
  id: TipId
  cases: number
  chances: number
  /** Fotograma de cada caso. */
  moments: number[]
  /** Casos seguidos de un gol en contra. */
  conceded: number
}

export interface Tip extends Check { title: string; advice: string }

const TEXTS: Record<TipId, { title(cases: number, chances: number): string; advice: string }> = {
  ahead: {
    title: (n, m) => `Quedaste por delante del balón en ${n} de ${m} goles recibidos`,
    advice: 'Cuando tu equipo pierda el balón, vuelve primero hacia tu portería y luego ve a por él.'
  },
  dangerousLoss: {
    title: (n, m) => `${n} de tus ${m} pérdidas cerca de tu portería acabaron en tiro o gol rival`,
    advice: 'En esa zona, despeja o juega hacia la banda antes que arriesgar por el centro.'
  },
  blockedShot: {
    title: (n, m) => `Tiraste con la portería tapada en ${n} de ${m} tiros`,
    advice: 'Antes de tirar, muévete para abrir ángulo o pásala a un compañero.'
  },
  crowding: {
    title: (n, m) => `Te pegaste a un compañero en ${n} de ${m} ataques rivales`,
    advice: 'Si un compañero ya presiona, cubre un pase o el camino a tu portería.'
  },
  freeTeammate: {
    title: (n, m) => `Tenías un compañero libre en ${n} de ${m} pérdidas`,
    advice: 'Mira dónde están tus compañeros antes de recibir y suéltala antes.'
  }
}

interface Point { x: number; y: number }

/** Revisa las cinco reglas para un jugador (posición en `stats.players`). */
export function computeTips(data: ReplayData, match: Match, stats: Stats, player: number): { tips: Tip[]; checks: Check[] } {
  const me = stats.players[player]!
  const rival: TeamId = me.team === 1 ? 2 : 1
  const field = readField(data, match)
  const ownGoal = field.goal(me.team)
  const rivalGoal = field.goal(rival)
  const here = (frame: number) => field.on(frame, me.team).find((p) => me.ids.includes(p.id))
  const mates = (frame: number) => field.on(frame, me.team).filter((p) => !me.ids.includes(p.id))
  const conceded = stats.events.filter((e) => e.type === 'goal' && e.team === rival)
  const teamSize = averageTeamSize(data, match)
  const length = ownGoal && rivalGoal ? distance(ownGoal.center, rivalGoal.center) : 0

  const checks: Check[] = []
  function add(id: TipId, chances: number, moments: number[]): void {
    checks.push({
      id, chances, moments, cases: moments.length,
      conceded: moments.filter((f) => conceded.some((g) => g.frame >= f && g.frame - f <= TIP_RULES.concededFrames)).length
    })
  }

  if (ownGoal && teamSize <= TIP_RULES.ahead.maxTeam) {
    const frames = conceded.map((g) => g.touchFrame!).filter((f) => here(f))
    add('ahead', frames.length, frames.filter((f) =>
      distance(here(f)!, ownGoal.center) > distance(field.ball(f), ownGoal.center) + length * TIP_RULES.ahead.margin))
  }

  const losses = stats.events.filter((e) => e.type === 'loss' && e.player === player)
  if (ownGoal && rivalGoal) {
    const near = losses.filter((e) => distance(field.ball(e.frame), ownGoal.center) < length * TIP_RULES.dangerousLoss.zone)
    const punished = (loss: StatEvent) => stats.events.some((e) =>
      e.team === rival && (e.type === 'shot' || e.type === 'goal') &&
      e.frame >= loss.frame && e.frame - loss.frame <= TIP_RULES.dangerousLoss.frames)
    add('dangerousLoss', near.length, near.filter(punished).map((e) => e.frame))

    const shots = stats.events.filter((e) => e.type === 'shot' && e.player === player)
    const scored = (shot: StatEvent) => stats.events.some((e) =>
      e.type === 'goal' && !e.own && e.player === player && e.frame >= shot.frame && e.touchFrame! <= shot.frame)
    add('blockedShot', shots.length, shots.filter((e) => !scored(e) &&
      coveredShare(field.ball(e.frame), rivalGoal, field.on(e.frame, rival)) >= TIP_RULES.blockedShot.covered).map((e) => e.frame))
  }

  if (teamSize > 1) {
    const { chances, moments } = crowdedAttacks(match, stats, rival, (f) => {
      const at = here(f)
      if (!at) return null
      // En el área propia es normal juntarse.
      if (ownGoal && distance(field.ball(f), ownGoal.center) < length * TIP_RULES.crowding.zone) return false
      return isCrowded(at, mates(f), field.on(f, rival))
    })
    add('crowding', chances, moments)
    const free = losses.filter((e) => hasFreeTeammate(field.ball(e.touchFrame!), mates(e.touchFrame!), field.on(e.touchFrame!, rival)))
    add('freeTeammate', losses.length, free.map((e) => e.touchFrame!))
  }

  const share = (c: Check) => c.cases / c.chances
  const tips = checks
    .filter((c) => c.cases >= TIP_RULES.minCases && share(c) >= TIP_RULES[c.id].minShare)
    .sort((a, b) => b.conceded - a.conceded || share(b) - share(a))
    .slice(0, TIP_RULES.maxTips)
    .map((c): Tip => ({ ...c, title: TEXTS[c.id].title(c.cases, c.chances), advice: TEXTS[c.id].advice }))
  return { tips, checks }
}

interface GoalMouth { center: Point; posts: [Point, Point] }
interface OnPitch extends Point { id: number; radius: number }

function readField(data: ReplayData, match: Match) {
  return {
    ball(frame: number): Point {
      const at = (frame - match.startFrame) * match.discCount * DISC_STRIDE
      return { x: match.discs[at]!, y: match.discs[at + 1]! }
    },
    on: (frame: number, team: TeamId): OnPitch[] => data.players.filter((p) => p.team[frame] === team)
      .map((p) => ({ id: p.id, x: p.pos[frame * 2]!, y: p.pos[frame * 2 + 1]!, radius: p.radius[frame]! })),
    goal(team: TeamId): GoalMouth | null {
      const g = match.stadium.goals.find((goal) => goal.team === team)
      return g ? {
        center: { x: (g.x0 + g.x1) / 2, y: (g.y0 + g.y1) / 2 }, posts: [{ x: g.x0, y: g.y0 }, { x: g.x1, y: g.y1 }]
      } : null
    }
  }
}

const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y)

/** Jugadores por equipo, de media, mientras se juega. */
export function averageTeamSize(data: ReplayData, match: Match): number {
  let players = 0
  let frames = 0
  for (let f = match.startFrame; f <= match.endFrame; f += FPS) {
    if (!data.playing[f]) continue
    frames++
    for (const p of data.players) if (p.team[f]) players++
  }
  return frames ? players / frames / 2 : 0
}

/** Parte de la portería que tapan los rivales, vista desde el balón: de 0 a 1. */
function coveredShare(from: Point, goal: GoalMouth, rivals: OnPitch[]): number {
  const angle = (p: Point) => Math.atan2(p.y - from.y, p.x - from.x)
  const middle = angle(goal.center)
  const relative = (value: number) => Math.atan2(Math.sin(value - middle), Math.cos(value - middle))
  const [a, b] = goal.posts.map((p) => relative(angle(p))).sort((x, y) => x - y) as [number, number]
  const limit = distance(from, goal.center)
  const shadows = rivals.flatMap((r): [number, number][] => {
    const d = distance(from, r)
    const side = relative(angle(r))
    if (d >= limit || Math.abs(side) > Math.PI / 2) return []
    const half = Math.asin(Math.min(1, r.radius / d))
    const shadow: [number, number] = [Math.max(a, side - half), Math.min(b, side + half)]
    return shadow[1] > shadow[0] ? [shadow] : []
  }).sort((x, y) => x[0] - y[0])

  let covered = 0
  let reached = a
  for (const [start, end] of shadows) {
    covered += Math.max(0, end - Math.max(start, reached))
    reached = Math.max(reached, end)
  }
  return b > a ? covered / (b - a) : 0
}

/** Ataques rivales y, en cada uno, la primera vez que el jugador estuvo pegado a un compañero. */
function crowdedAttacks(match: Match, stats: Stats, rival: TeamId, crowdedAt: (frame: number) => boolean | null) {
  const { frames } = TIP_RULES.crowding
  const moments: number[] = []
  let chances = 0
  let played = 0
  let close = 0
  let found = false
  for (let i = 0; i <= stats.owner.length; i++) {
    const crowded = stats.owner[i] === rival ? crowdedAt(match.startFrame + i) : null
    if (crowded === null) {
      played = close = 0
      found = false
      continue
    }
    // Un ataque más corto no da tiempo a colocarse.
    if (++played === frames) chances++
    close = crowded ? close + 1 : 0
    if (close === frames && !found) {
      found = true
      moments.push(match.startFrame + i - frames + 1)
    }
  }
  return { chances, moments }
}

function isCrowded(me: OnPitch, mates: OnPitch[], rivals: OnPitch[]): boolean {
  const { distance: limit, marking } = TIP_RULES.crowding
  const marked = (p: OnPitch) => {
    const nearest = rivals.toSorted((a, b) => distance(a, p) - distance(b, p))[0]
    return nearest && distance(nearest, p) < marking ? nearest.id : null
  }
  const mine = marked(me)
  return mates.some((mate) => {
    if (distance(mate, me) >= limit) return false
    const theirs = marked(mate)
    // Cada uno con su rival: están defendiendo bien.
    return mine === null || theirs === null || mine === theirs
  })
}

function hasFreeTeammate(ball: Point, mates: OnPitch[], rivals: OnPitch[]): boolean {
  const { space, lane, near, far } = TIP_RULES.freeTeammate
  return mates.some((mate) => {
    const length = distance(ball, mate)
    if (length < near || length > far) return false
    return rivals.every((r) => distance(r, mate) >= space && !cutsLane(r, ball, mate, lane))
  })
}

/** Un rival por detrás del balón presiona, pero no corta el pase. */
function cutsLane(p: Point, from: Point, to: Point, width: number): boolean {
  const dx = to.x - from.x
  const dy = to.y - from.y
  const t = ((p.x - from.x) * dx + (p.y - from.y) * dy) / (dx * dx + dy * dy)
  if (t <= 0 || t > 1) return false
  return distance(p, { x: from.x + dx * t, y: from.y + dy * t }) < width
}
