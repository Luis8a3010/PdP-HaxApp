import { DISC_STRIDE, FPS, type Match, type ReplayData, type StadiumShape, type TeamId, type Touch } from '../replay/types'

/** Umbrales de todas las estadísticas. */
export const RULES = {
  /** Un salto del balón mayor que este en un fotograma es una recolocación. */
  jumpDistance: 25,
  /** El rival debe conservar el balón este tiempo, y no solo rozarlo, para que sea una pérdida. */
  lossFrames: 0.5 * FPS,
  /** Un tiro debe llegar a la línea de gol en este tiempo. */
  shotFrames: 2 * FPS,
  /** Parte del ancho de la portería por fuera de cada poste que aún cuenta como tiro. */
  shotMargin: 0.5,
  /** Un gol este tiempo después del toque del rival anula la atajada. */
  saveFrames: FPS,
  /** El choque de un jugador justo tras su propia patada es parte de ella. */
  ownContactFrames: 6
}

export type EventType = 'goal' | 'shot' | 'save' | 'pass' | 'loss'

export interface StatEvent {
  type: EventType
  frame: number
  /** En un gol, el equipo que marca, aunque sea en propia. */
  team: TeamId
  /** Posición en `players`. */
  player: number
  assist?: number
  /** En un gol, el último toque. En una pérdida, el último toque de quien la pierde. */
  touchFrame?: number
  own?: boolean
  onTarget?: boolean
}

interface Counts {
  goals: number
  touches: number
  passes: number
  losses: number
  /** `null` si el mapa no tiene porterías reconocibles. */
  shots: number | null
  onTarget: number | null
  saves: number | null
}

export interface PlayerStats extends Counts {
  /** Un jugador que sale y vuelve a entrar cambia de id. */
  ids: number[]
  name: string
  team: TeamId
  minutes: number
  assists: number
  ownGoals: number
}

export interface TeamStats extends Counts {
  /** De 0 a 1, o `null` si nadie tocó el balón. */
  possession: number | null
}

export type MatchStats =
  | { available: false; reason: string }
  | {
    available: true
    events: StatEvent[]
    players: PlayerStats[]
    teams: { red: TeamStats; blue: TeamStats }
    /** Equipo que tiene el balón en cada fotograma desde `startFrame`; 0 en saques y pausas. */
    owner: Uint8Array
  }

const otherTeam = (team: TeamId): TeamId => (team === 1 ? 2 : 1)

export function computeStats(data: ReplayData, match: Match): MatchStats {
  if (match.ballCount !== 1) {
    return { available: false, reason: 'Las estadísticas solo funcionan en mapas con un único balón.' }
  }
  const hasGoals = [1, 2].every((team) => match.stadium.goals.some((g) => g.team === team))
  const { players, rowOf } = playerRows(data, match, hasGoals)
  const ball = ballState(match)
  const { events, possession, owner } = readPlays(data, match, ball, rowOf, hasGoals)

  for (const event of events) {
    const player = players[event.player]!
    if (event.type === 'pass') player.passes++
    else if (event.type === 'loss') player.losses++
    else if (event.type === 'save') player.saves!++
    else if (event.type === 'shot') {
      player.shots!++
      if (event.onTarget) player.onTarget!++
    } else {
      if (event.own) player.ownGoals++
      else player.goals++
      if (event.assist !== undefined) players[event.assist]!.assists++
    }
  }
  for (const touch of match.touches) {
    const index = rowOf(touch)
    if (index !== undefined) players[index]!.touches++
  }

  const total = possession[1] + possession[2]
  const team = (id: TeamId, goals: number): TeamStats => {
    const own = players.filter((p) => p.team === id)
    const sum = (key: keyof Counts) => own.reduce((acc, p) => acc + (p[key] ?? 0), 0)
    return {
      goals, possession: total ? possession[id] / total : null,
      touches: sum('touches'), passes: sum('passes'), losses: sum('losses'),
      shots: hasGoals ? sum('shots') : null,
      onTarget: hasGoals ? sum('onTarget') : null,
      saves: hasGoals ? sum('saves') : null
    }
  }
  const goalsOf = (id: TeamId) => match.goals.filter((g) => g.team === id).length
  return { available: true, events, owner, players, teams: { red: team(1, goalsOf(1)), blue: team(2, goalsOf(2)) } }
}

/** Una fila por nick y equipo. Dos jugadores con el mismo nick a la vez van aparte. */
function playerRows(data: ReplayData, match: Match, hasGoals: boolean) {
  const rows: (PlayerStats & { last: number })[] = []
  const index = new Map<string, number>()
  const stints: { id: number; name: string; team: TeamId; first: number; last: number; frames: number }[] = []

  for (const track of data.players) {
    for (const team of [1, 2] as const) {
      let first = -1
      let last = -1
      let frames = 0
      for (let f = match.startFrame; f <= match.endFrame; f++) {
        if (track.team[f] !== team) continue
        if (first < 0) first = f
        last = f
        if (data.playing[f]) frames++
      }
      if (first >= 0) stints.push({ id: track.id, name: track.name, team, first, last, frames })
    }
  }
  stints.sort((a, b) => a.first - b.first)
  for (const s of stints) {
    let at = rows.findIndex((r) => r.name === s.name && r.team === s.team && r.last < s.first)
    if (at < 0) {
      const shot = hasGoals ? 0 : null
      at = rows.push({
        ids: [], name: s.name, team: s.team, last: 0, minutes: 0, goals: 0, assists: 0, ownGoals: 0,
        touches: 0, passes: 0, losses: 0, shots: shot, onTarget: shot, saves: shot
      }) - 1
    }
    const row = rows[at]!
    row.ids.push(s.id)
    row.last = s.last
    row.minutes += s.frames / (FPS * 60)
    index.set(`${s.id}:${s.team}`, at)
  }

  const tracks = new Map(data.players.map((p) => [p.id, p]))
  return {
    players: rows.map(({ last: _, ...row }): PlayerStats => row),
    rowOf: (touch: Touch) => index.get(`${touch.player}:${tracks.get(touch.player)?.team[touch.frame]}`)
  }
}

interface BallState {
  x(frame: number): number
  y(frame: number): number
  /** El balón espera un saque. */
  dead(frame: number): boolean
  /** El balón se recolocó en este fotograma. */
  jumped(frame: number): boolean
}

function ballState(match: Match): BallState {
  const { discs, startFrame, endFrame } = match
  const stride = match.discCount * DISC_STRIDE
  const at = (frame: number) => (Math.min(Math.max(frame, startFrame), endFrame) - startFrame) * stride
  const x = (frame: number) => discs[at(frame)]!
  const y = (frame: number) => discs[at(frame) + 1]!
  const color = (frame: number) => discs[at(frame) + 3]!

  // Los mapas de Real Soccer colorean el balón mientras se espera un saque.
  const colors = new Map<number, number>()
  for (let f = startFrame; f <= endFrame; f++) colors.set(color(f), (colors.get(color(f)) ?? 0) + 1)
  const [usual, frames] = [...colors].reduce((a, b) => (b[1] > a[1] ? b : a))
  const colorMeansDead = frames > (endFrame - startFrame + 1) / 2

  return {
    x, y,
    dead: (f) => colorMeansDead && color(f) !== usual,
    jumped: (f) => Math.hypot(x(f) - x(f - 1), y(f) - y(f - 1)) > RULES.jumpDistance
  }
}

interface LastTouch { row: number; team: TeamId; kind: Touch['kind']; frame: number; restart: boolean; shot: StatEvent | null }

/** Recorre la partida y convierte los toques en jugadas. */
function readPlays(
  data: ReplayData, match: Match, ball: BallState, rowOf: (touch: Touch) => number | undefined, hasGoals: boolean
) {
  const events: StatEvent[] = []
  const possession = { 1: 0, 2: 0 }
  const owner = new Uint8Array(match.endFrame - match.startFrame + 1)
  let last: LastTouch | null = null
  /** Último compañero distinto que tocó antes, sin que el rival llegara a conservar el balón. */
  let previous: number | null = null
  /** Tiro a puerta tocado por un rival, a la espera de saber si entra. */
  let deflected: { shot: LastTouch; previous: number | null; row: number; team: TeamId; frame: number } | null = null
  /** Cambio de equipo a la espera de saber si el rival conserva el balón. */
  let turnover: { from: LastTouch; previous: number | null; loss: boolean; frame: number; held: number; firm: boolean } | null = null
  let nextTouch = 0
  let nextGoal = 0

  function settleDeflected(): void {
    if (deflected) events.push({ type: 'save', frame: deflected.frame, team: deflected.team, player: deflected.row })
    deflected = null
  }

  function settleTurnover(): void {
    if (turnover?.loss) {
      const { from, frame } = turnover
      events.push({ type: 'loss', frame, touchFrame: from.frame, team: from.team, player: from.row })
    }
    turnover = null
  }

  function breakPlay(): void {
    settleDeflected()
    last = null
    previous = null
    turnover = null
  }

  function onTouch(touch: Touch, dead: boolean): void {
    const row = rowOf(touch)
    if (row === undefined) return
    const { frame, kind } = touch
    const team = data.players.find((p) => p.id === touch.player)!.team[frame] as TeamId
    if (last?.row === row && last.kind === 'kick' && kind === 'contact' && frame - last.frame <= RULES.ownContactFrames) return

    if (dead) previous = null
    else if (last && last.team !== team) {
      if (deflected && deflected.team !== team) settleDeflected()
      if (last.shot?.onTarget) deflected = { shot: last, previous, row, team, frame }
      if (turnover) {
        // El balón volvió antes de tiempo: era un rebote y la jugada sigue.
        previous = turnover.from.row === row ? turnover.previous : turnover.from.row
        turnover = null
      } else {
        turnover = { from: last, previous, loss: !last.shot && !last.restart, frame, held: 0, firm: kind === 'kick' }
        previous = null
      }
    } else if (last && last.row !== row) {
      if (turnover) turnover.firm = true
      if (last.kind === 'kick') {
        // Lo que recibe un compañero es un pase, aunque fuera hacia la portería.
        if (last.shot) events.splice(events.indexOf(last.shot), 1)
        events.push({ type: 'pass', frame: last.frame, team, player: last.row })
      }
      previous = last.row
    }
    else if (last && turnover) turnover.firm = true
    const restart: boolean = dead || (last?.row === row && last.restart && last.kind === 'contact')
    last = { row, team, kind, frame, restart, shot: null }
    if (kind !== 'kick' || !hasGoals) return
    // Mientras se espera el saque solo importa la patada que pone el balón en juego.
    if (dead && ball.dead(frame + 10)) return
    const aim = aimAt(match, ball, frame, team)
    if (!aim) return
    last.shot = { type: 'shot', frame, team, player: row, onTarget: aim === 'target' }
    events.push(last.shot)
  }

  function onGoal(frame: number, team: TeamId): void {
    let author = last
    let assist = previous
    if (last && last.team !== team && deflected && frame - deflected.frame <= RULES.saveFrames) {
      // Un tiro a puerta que un rival solo rozó sigue siendo de quien tiró.
      author = deflected.shot
      assist = deflected.previous
      deflected = null
    }
    // El equipo que marca le quitó el balón a su rival justo antes.
    if (turnover && turnover.from.team !== team) settleTurnover()
    if (author) {
      const own = author.team !== team
      if (!own && hasGoals) {
        if (author.shot) author.shot.onTarget = true
        else events.push({ type: 'shot', frame: author.frame, team, player: author.row, onTarget: true })
      }
      events.push({
        type: 'goal', frame, touchFrame: last!.frame, team, player: author.row,
        ...(own ? { own } : {}), ...(!own && assist !== null ? { assist } : {})
      })
    }
    breakPlay()
  }

  let wasDead = false
  for (let f = match.startFrame; f <= match.endFrame; f++) {
    const dead = ball.dead(f)
    if ((dead && !wasDead) || ball.jumped(f)) breakPlay()
    // El color se apaga con la propia patada de saque.
    while (match.touches[nextTouch] && match.touches[nextTouch]!.frame <= f) onTouch(match.touches[nextTouch++]!, dead || wasDead)
    wasDead = dead

    const holder = last as LastTouch | null
    if (data.playing[f] && !dead && holder) {
      possession[holder.team]++
      owner[f - match.startFrame] = holder.team
      const pending = turnover as { held: number; firm: boolean } | null
      // Un roce suelto solo desvía el balón: para conservarlo hay que patearlo o volver a tocarlo.
      if (pending && ++pending.held > RULES.lossFrames && pending.firm) settleTurnover()
    }
    const pendingSave = deflected as { frame: number } | null
    if (pendingSave && f - pendingSave.frame > RULES.saveFrames) settleDeflected()
    while (match.goals[nextGoal] && match.goals[nextGoal]!.frame <= f) onGoal(f, match.goals[nextGoal++]!.team)
  }
  settleDeflected()
  events.sort((a, b) => a.frame - b.frame)
  return { events, possession, owner }
}

type Aim = 'target' | 'near' | null

/** Adónde va una patada si nadie más toca el balón. */
function aimAt(match: Match, ball: BallState, frame: number, team: TeamId): Aim {
  const { goals } = match.stadium
  const x = ball.x(frame + 1)
  const y = ball.y(frame + 1)
  const vx = ball.x(frame + 2) - x
  const vy = ball.y(frame + 2) - y
  const distance = (side: TeamId) => Math.min(...goals.filter((g) => g.team === side)
    .map((g) => Math.hypot((g.x0 + g.x1) / 2 - x, (g.y0 + g.y1) / 2 - y)))
  if (distance(otherTeam(team)) >= distance(team)) return null

  const d = match.ballDamping
  const reach = d < 1 ? (1 - d ** RULES.shotFrames) / (1 - d) : RULES.shotFrames
  let best: Aim = null
  for (const goal of goals) {
    if (goal.team !== otherTeam(team)) continue
    const along = crossing(goal, x, y, vx * reach, vy * reach)
    if (along === null) continue
    if (along >= 0 && along <= 1) return 'target'
    if (along >= -RULES.shotMargin && along <= 1 + RULES.shotMargin) best = 'near'
  }
  return best
}

/** Punto de la línea de gol por el que pasa el recorrido: 0 y 1 son los postes. */
function crossing(goal: StadiumShape['goals'][number], x: number, y: number, dx: number, dy: number): number | null {
  const gx = goal.x1 - goal.x0
  const gy = goal.y1 - goal.y0
  const det = dx * gy - dy * gx
  if (det === 0) return null
  const travelled = ((goal.x0 - x) * gy - (goal.y0 - y) * gx) / det
  if (travelled < 0 || travelled > 1) return null
  return ((goal.x0 - x) * dy - (goal.y0 - y) * dx) / det
}
