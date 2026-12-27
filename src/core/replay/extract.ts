import { openReplay, ReplayError, type HaxStadium, type HaxTeamColors } from './engine'
import {
  DISC_STRIDE, FPS,
  type Change, type Goal, type Kit, type Match, type PlayerTrack, type ReplayData, type StadiumShape, type TeamId, type Touch
} from './types'

const MAX_FRAMES = 6 * 60 * 60 * FPS
// De fotograma en fotograma: en pausa no hay ticks, y aun así entran y salen jugadores.
const STEP_MS = 1000 / FPS

/** Contactos separados por estos fotogramas o menos son el mismo. */
const CONTACT_GAP = 6
/** Grupo de colisión de los discos que marcan gol. */
const SCORE_GROUP = 128

interface OpenMatch extends Match {
  sawStart: boolean
  /** Ya hubo un ganador, aunque la sala no la haya cerrado. */
  finished: boolean
  lastFrame: number
  pendingGoals: Goal[]
  lastContact: Map<number, number>
}

export function extractReplay(bytes: Uint8Array, opts: { onProgress?(ratio: number): void } = {}): ReplayData {
  const tracks = new Map<number, PlayerTrack>()
  const matches: Match[] = []
  const kits: ReplayData['kits'] = { red: [], blue: [] }
  let match: OpenMatch | null = null

  const engine = openReplay(bytes, {
    onGameTick: () => sample(),
    onGameStart: () => { closeMatch(false); trimLast(frameNow() - 1); openMatch(true) },
    onGameEnd: () => { if (match) match.finished = true },
    onGameStop: () => closeMatch(false),
    onPlayerBallKick: (player) => touch(player, 'kick'),
    onCollisionDiscVsDisc: (disc1, player1, disc2, player2) => {
      const player = disc1 === 0 ? player2 : disc2 === 0 ? player1 : null
      if (player != null) touch(player, 'contact')
    },
    onTeamGoal: (team) => {
      match?.pendingGoals.push({ frame: frameNow(), team: team as TeamId, red: match.red, blue: match.blue })
    }
  })
  const { reader } = engine
  const frameCount = reader.maxFrameNo + 1
  if (frameCount > MAX_FRAMES) {
    engine.destroy()
    throw new ReplayError('tooLong')
  }
  const clock = new Float32Array(frameCount)
  const paused = new Uint8Array(frameCount)
  const playing = new Uint8Array(frameCount)

  function frameNow(): number {
    return Math.min(reader.getCurrentFrameNo(), frameCount - 1)
  }

  function touch(player: number, kind: Touch['kind']): void {
    const state = reader.gameState?.state
    if (!match || (state !== 0 && state !== 1)) return
    const frame = Math.max(frameNow(), match.startFrame)
    if (kind === 'contact') {
      const last = match.lastContact.get(player)
      match.lastContact.set(player, frame)
      if (last !== undefined && frame - last <= CONTACT_GAP) return
    }
    match.touches.push({ frame, player, kind })
  }

  function openMatch(sawStart: boolean): void {
    const game = reader.gameState
    if (!game) return
    const startFrame = frameNow()
    const discCount = game.physicsState.discs.length - reader.state.players.filter((p) => p.disc).length
    match = {
      startFrame, endFrame: startFrame, goals: [], touches: [], pendingGoals: [], activeFrames: 0,
      lastContact: new Map(),
      red: game.redScore, blue: game.blueScore,
      partial: !sawStart, sawStart, finished: false, lastFrame: startFrame - 1,
      ballCount: game.physicsState.discs.slice(0, discCount).filter((d) => d.cGroup & SCORE_GROUP).length,
      ballDamping: game.physicsState.discs[0]!.damping,
      stadium: shapeOf(game.stadium), discCount,
      discs: new Float32Array(FPS * 60 * discCount * DISC_STRIDE)
    }
    sample()
  }

  function closeMatch(cutByEnd: boolean): void {
    if (!match) return
    const { sawStart, finished, lastFrame: _, lastContact: __, pendingGoals, ...closed } = match
    fillPause(match, frameNow())
    // Un gol en el último fotograma puede no haber llegado al marcador.
    for (const goal of pendingGoals) {
      if (goal.team === 1) closed.red++
      else closed.blue++
      closed.goals.push({ ...goal, red: closed.red, blue: closed.blue })
    }
    closed.endFrame = match.lastFrame
    closed.partial = !sawStart || (cutByEnd && !finished)
    closed.discs = match.discs.slice(0, (closed.endFrame - closed.startFrame + 1) * closed.discCount * DISC_STRIDE)
    match = null
    if (closed.endFrame > closed.startFrame) matches.push(closed)
  }

  /** La partida nueva reescribe su primer fotograma: la anterior acaba uno antes. */
  function trimLast(endFrame: number): void {
    const last = matches.at(-1)
    if (!last || last.endFrame <= endFrame) return
    last.endFrame = endFrame
    last.discs = last.discs.slice(0, (endFrame - last.startFrame + 1) * last.discCount * DISC_STRIDE)
    if (endFrame <= last.startFrame) matches.pop()
  }

  /** Los fotogramas sin tick repiten el último conocido. */
  function fillPause(m: OpenMatch, until: number): void {
    const from = m.lastFrame
    if (from < m.startFrame) return
    for (let f = from + 1; f <= until; f++) {
      clock[f] = clock[from]!
      paused[f] = 1
      for (const t of tracks.values()) {
        t.pos.copyWithin(f * 2, from * 2, from * 2 + 2)
        t.radius[f] = t.radius[from]!
        t.team[f] = t.team[from]!
      }
      reserve(m, f)
      const size = m.discCount * DISC_STRIDE
      const source = (from - m.startFrame) * size
      m.discs.copyWithin((f - m.startFrame) * size, source, source + size)
      m.lastFrame = f
    }
  }

  function reserve(m: OpenMatch, frame: number): void {
    const needed = (frame - m.startFrame + 1) * m.discCount * DISC_STRIDE
    if (needed <= m.discs.length) return
    const grown = new Float32Array(Math.max(needed, m.discs.length * 2))
    grown.set(m.discs)
    m.discs = grown
  }

  function sample(): void {
    const game = reader.gameState
    if (!game || !match) return
    const m = match
    const frame = frameNow()
    if (frame < m.startFrame) return
    fillPause(m, frame - 1)

    clock[frame] = game.timeElapsed
    paused[frame] = game.paused ? 1 : 0
    playing[frame] = game.state === 1 && !game.paused ? 1 : 0

    if (game.redScore !== m.red || game.blueScore !== m.blue) {
      m.red = game.redScore
      m.blue = game.blueScore
      const goal = m.pendingGoals.shift()
      if (goal) m.goals.push({ ...goal, red: m.red, blue: m.blue })
    }

    // Un mismo fotograma puede muestrearse dos veces, con alguien que ya no está.
    for (const track of tracks.values()) {
      track.team[frame] = 0
      track.pos.fill(NaN, frame * 2, frame * 2 + 2)
    }
    for (const player of reader.state.players) {
      if (!player.disc) continue
      const track = trackOf(player.id, player.name)
      track.pos[frame * 2] = player.disc.pos.x
      track.pos[frame * 2 + 1] = player.disc.pos.y
      track.radius[frame] = player.disc.radius
      track.team[frame] = player.team.id
      track.kicking[frame] = player.isKicking ? 1 : 0
      record(track.avatar, frame, player.headlessAvatar || player.avatar || String(player.avatarNumber))
    }

    reserve(m, frame)
    const discs = game.physicsState.discs
    let at = (frame - m.startFrame) * m.discCount * DISC_STRIDE
    for (let i = 0; i < m.discCount; i++) {
      const disc = discs[i]!
      m.discs[at++] = disc.pos.x
      m.discs[at++] = disc.pos.y
      m.discs[at++] = disc.radius
      // Sin canal alfa cabe exacto en 32 bits. -1 significa transparente.
      m.discs[at++] = disc.color === -1 ? -1 : disc.color & 0xffffff
    }

    recordKit(kits.red, frame, reader.state.teamColors[1])
    recordKit(kits.blue, frame, reader.state.teamColors[2])
    m.lastFrame = frame
  }

  function trackOf(id: number, name: string): PlayerTrack {
    let track = tracks.get(id)
    if (!track) {
      track = {
        id, name, avatar: [],
        pos: new Float32Array(frameCount * 2).fill(NaN),
        radius: new Float32Array(frameCount),
        team: new Uint8Array(frameCount),
        kicking: new Uint8Array(frameCount)
      }
      tracks.set(id, track)
    }
    return track
  }

  const opening = reader.gameState
  // Un replay puede empezar justo en el saque inicial.
  if (opening) openMatch(opening.timeElapsed < 1 && opening.redScore + opening.blueScore === 0)
  let reported = 0
  while (engine.advance(STEP_MS)) {
    if (reader.gameState?.paused) sample()
    const ratio = Math.floor((reader.getCurrentFrameNo() / frameCount) * 100) / 100
    if (ratio > reported && ratio < 1) {
      reported = ratio
      opts.onProgress?.(ratio)
    }
  }
  closeMatch(true)
  engine.destroy()
  for (const m of matches) {
    for (let f = m.startFrame; f <= m.endFrame; f++) if (!paused[f]) m.activeFrames++
  }
  opts.onProgress?.(1)

  return { frameCount, players: [...tracks.values()], clock, paused, playing, kits, matches }
}

function record<T>(changes: Change<T>[], frame: number, value: T): void {
  if (changes.at(-1)?.value !== value) changes.push({ frame, value })
}

function recordKit(changes: Change<Kit>[], frame: number, colors: HaxTeamColors | null | undefined): void {
  if (!colors) return
  const last = changes.at(-1)?.value
  const same = last && last.angle === colors.angle && last.text === colors.text &&
    last.stripes.length === colors.inner.length && last.stripes.every((c, i) => c === colors.inner[i])
  if (!same) changes.push({ frame, value: { angle: colors.angle, text: colors.text, stripes: [...colors.inner] } })
}

function shapeOf(s: HaxStadium): StadiumShape {
  return {
    name: s.name,
    width: s.width,
    height: s.height,
    background: {
      type: s.bgType, color: s.bgColor, width: s.bgWidth, height: s.bgHeight,
      kickOffRadius: s.bgKickOffRadius, cornerRadius: s.bgCornerRadius
    },
    segments: s.segments.filter((g) => g.vis).map((g) => ({
      x0: g.v0.pos.x, y0: g.v0.pos.y, x1: g.v1.pos.x, y1: g.v1.pos.y, color: g.color,
      arc: g.arcCenter && Number.isFinite(g.arcRadius)
        ? { x: g.arcCenter.x, y: g.arcCenter.y, radius: g.arcRadius }
        : null
    })),
    joints: s.joints.filter((j) => j.color >= 0).map((j) => ({ from: j.d0, to: j.d1, color: j.color })),
    goals: s.goals.map((g) => ({ x0: g.p0.x, y0: g.p0.y, x1: g.p1.x, y1: g.p1.y, team: g.team.id }))
  }
}
