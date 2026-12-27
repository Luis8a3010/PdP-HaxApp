import type { Goal, Match, PlayerTrack, ReplayData, TeamId, Touch } from '../../src/core/replay/types'

export const WHITE = 0xffffff
const RED_GOAL = { x0: -400, y0: -50, x1: -400, y1: 50, team: 1 }
const BLUE_GOAL = { x0: 400, y0: 50, x1: 400, y1: -50, team: 2 }

interface Scene {
  length?: number
  /** Nombre y equipo por id. Con una lista, el equipo cambia en cada fotograma indicado. */
  players: Record<number, [name: string, team: number | [frame: number, team: number][]]>
  /** Posiciones del balón: se mueve en línea recta de una a otra. */
  ball: [frame: number, x: number, y: number][]
  touches: [frame: number, player: number, kind?: Touch['kind']][]
  goals?: [frame: number, team: TeamId][]
  /** Tramos en los que el balón espera un saque. */
  dead?: [from: number, to: number][]
  paused?: [from: number, to: number][]
  match?: Partial<Match>
  noGoals?: boolean
  /** Dónde está cada jugador. Con una lista, se mueve en cada fotograma indicado. */
  at?: Record<number, [x: number, y: number] | [frame: number, x: number, y: number][]>
}

/** Partida mínima: cancha de 800 x 400 con la portería roja a la izquierda y la azul a la derecha. */
export function scene(s: Scene): { data: ReplayData; match: Match } {
  const length = s.length ?? 300
  const inside = (ranges: [number, number][] | undefined, f: number) => !!ranges?.some(([a, b]) => f >= a && f < b)

  const discs = new Float32Array(length * 4)
  for (let f = 0; f < length; f++) {
    const next = s.ball.findIndex(([frame]) => frame > f)
    const a = s.ball[next < 0 ? s.ball.length - 1 : Math.max(next - 1, 0)]!
    const b = next < 0 ? a : s.ball[next]!
    const t = b[0] === a[0] ? 0 : Math.max(f - a[0], 0) / (b[0] - a[0])
    discs.set([a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, 10, inside(s.dead, f) ? 0xff3f34 : WHITE], f * 4)
  }

  const playing = new Uint8Array(length).fill(1)
  const paused = new Uint8Array(length)
  for (let f = 0; f < length; f++) {
    if (inside(s.paused, f)) { paused[f] = 1; playing[f] = 0 }
    if (s.goals?.some(([g]) => f > g && f <= g + 60)) playing[f] = 0
  }

  const players = Object.entries(s.players).map(([id, [name, team]]): PlayerTrack => {
    const teams = new Uint8Array(length)
    for (const [from, value] of typeof team === 'number' ? [[0, team] as const] : team) teams.fill(value, from)
    const pos = new Float32Array(length * 2)
    const place = s.at?.[Number(id)] ?? [0, 0]
    for (const [from, x, y] of Array.isArray(place[0]) ? place as [number, number, number][] : [[0, ...place] as number[]]) {
      for (let f = from!; f < length; f++) pos.set([x!, y!], f * 2)
    }
    teams.forEach((t, f) => { if (!t) pos.fill(NaN, f * 2, f * 2 + 2) })
    return {
      id: Number(id), name, avatar: [], pos, team: teams,
      radius: new Float32Array(length).fill(15), kicking: new Uint8Array(length)
    }
  })

  let red = 0
  let blue = 0
  const goals = (s.goals ?? []).map(([frame, team]): Goal => {
    if (team === 1) red++
    else blue++
    return { frame, team, red, blue }
  })
  const match: Match = {
    startFrame: 0, endFrame: length - 1, goals, red, blue, partial: false,
    activeFrames: playing.reduce((sum, p) => sum + p, 0),
    touches: s.touches.map(([frame, player, kind = 'kick']) => ({ frame, player, kind })),
    ballCount: 1, ballDamping: 0.99, discCount: 1, discs,
    stadium: {
      name: 'Prueba', width: 450, height: 250, segments: [], joints: [], goals: s.noGoals ? [] : [RED_GOAL, BLUE_GOAL],
      background: { type: 0, color: 0, width: 400, height: 200, kickOffRadius: 0, cornerRadius: 0 }
    },
    ...s.match
  }
  return {
    match,
    data: {
      frameCount: length, players, clock: Float32Array.from({ length }, (_, f) => f / 60),
      paused, playing, kits: { red: [], blue: [] }, matches: [match]
    }
  }
}
