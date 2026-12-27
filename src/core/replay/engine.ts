// Único archivo que conoce node-haxball. Carga solo su núcleo y le da un reloj
// propio, para simular el replay a máxima velocidad y sin acceso a la red.
import JSON5 from 'json5'
import abcHaxballAPI from 'node-haxball/src/api.js'
import pako from 'pako'

export interface Point { x: number; y: number }
export interface HaxDisc { pos: Point; radius: number; color: number; damping: number; cGroup: number }
export interface HaxPlayer {
  id: number
  name: string
  avatar: string | null
  headlessAvatar: string | null
  avatarNumber: number
  team: { id: number }
  isKicking: boolean
  disc: HaxDisc | null
}
export interface HaxStadium {
  name: string
  width: number
  height: number
  bgType: number
  bgColor: number
  bgWidth: number
  bgHeight: number
  bgKickOffRadius: number
  bgCornerRadius: number
  segments: { v0: { pos: Point }; v1: { pos: Point }; arcCenter: Point | null; arcRadius: number; color: number; vis: boolean }[]
  joints: { d0: number; d1: number; color: number }[]
  goals: { p0: Point; p1: Point; team: { id: number } }[]
}
export interface HaxGameState {
  /** 0 antes del saque, 1 en juego, 2 tras un gol, 3 terminada. */
  state: number
  timeElapsed: number
  redScore: number
  blueScore: number
  paused: boolean
  stadium: HaxStadium
  physicsState: { discs: HaxDisc[] }
}
export interface HaxTeamColors { angle: number; text: number; inner: number[] }
export interface ReplayReader {
  state: {
    players: HaxPlayer[]
    teamColors: (HaxTeamColors | null)[]
    getPlayer(id: number): HaxPlayer | null
  }
  gameState: HaxGameState | null
  maxFrameNo: number
  getCurrentFrameNo(): number
  setSpeed(speed: number): void
  destroy(): void
  onEnd?: () => void
}

export interface EngineCallbacks {
  onGameTick?(): void
  onGameStart?(): void
  onGameStop?(): void
  onGameEnd?(winner: number): void
  onTeamGoal?(team: number): void
  onAnnouncement?(text: string): void
  onPlayerBallKick?(player: number): void
  onCollisionDiscVsDisc?(disc1: number, player1: number | null, disc2: number, player2: number | null): void
}

export interface ReplayEngine {
  reader: ReplayReader
  /** Avanza la simulación. Devuelve `false` cuando el replay ha terminado. */
  advance(ms: number): boolean
  destroy(): void
}

const MESSAGES = {
  invalid: 'No es un replay válido',
  version: 'Versión de replay no compatible',
  tooLong: 'El replay es demasiado largo'
}

export class ReplayError extends Error {
  constructor(readonly code: keyof typeof MESSAGES, cause?: unknown) {
    super(MESSAGES[code], { cause })
    this.name = 'ReplayError'
  }
}

const SUPPORTED_VERSION = 3

function checkHeader(bytes: Uint8Array): void {
  if (bytes.length < 12 || String.fromCharCode(...bytes.subarray(0, 4)) !== 'HBR2') {
    throw new ReplayError('invalid')
  }
  const version = new DataView(bytes.buffer, bytes.byteOffset).getUint32(4)
  if (version !== SUPPORTED_VERSION) throw new ReplayError('version')
}

const MAX_INFLATED_BYTES = 100 * 1024 * 1024

/** Descomprime por partes y se detiene si un archivo pequeño se expande demasiado. */
function inflateRaw(bytes: Uint8Array): Uint8Array {
  const inflator = new pako.Inflate({ raw: true })
  const chunks: Uint8Array[] = []
  let size = 0
  inflator.onData = (chunk: Uint8Array) => {
    size += chunk.length
    if (size > MAX_INFLATED_BYTES) throw new ReplayError('tooLong')
    chunks.push(chunk)
  }
  inflator.push(bytes, true)
  if (inflator.err || !inflator.ended) throw new ReplayError('invalid')
  const result = new Uint8Array(size)
  let at = 0
  for (const chunk of chunks) {
    result.set(chunk, at)
    at += chunk.length
  }
  return result
}

/** node-haxball envuelve algunos errores: se recupera el nuestro si lo hay. */
function asReplayError(error: unknown, known: ReplayError | null): ReplayError {
  return error instanceof ReplayError ? error : known ?? new ReplayError('invalid', error)
}

class Unavailable {
  constructor() { throw new Error('Sin acceso a la red') }
}

export function openReplay(bytes: Uint8Array, callbacks: EngineCallbacks): ReplayEngine {
  checkHeader(bytes)

  let now = 0
  let nextId = 0
  let ended = false
  let inflateError: ReplayError | null = null
  const frames = new Map<number, () => void>()

  const api = abcHaxballAPI({
    setTimeout, clearTimeout, setInterval, clearInterval, console,
    requestAnimationFrame: (callback: () => void) => { frames.set(++nextId, callback); return nextId },
    cancelAnimationFrame: (id: number) => { frames.delete(id) },
    performance: { now: () => now },
    crypto: globalThis.crypto,
    RTCPeerConnection: Unavailable, RTCIceCandidate: Unavailable, RTCSessionDescription: Unavailable,
    WebSocket: Unavailable,
    fetch: () => { throw new Error('Sin acceso a la red') },
    JSON5,
    pako: {
      ...pako,
      inflateRaw: (data: Uint8Array) => {
        try {
          return inflateRaw(data)
        } catch (error) {
          if (error instanceof ReplayError) inflateError = error
          throw error
        }
      }
    }
  }, {})

  let reader: ReplayReader
  try {
    reader = api.Replay.read(bytes, callbacks)
  } catch (error) {
    throw asReplayError(error, inflateError)
  }
  reader.onEnd = () => { ended = true }
  reader.setSpeed(1) // El lector empieza en pausa.

  return {
    reader,
    advance(ms) {
      if (ended) return false
      now += ms
      const pending = [...frames.values()]
      frames.clear()
      try {
        for (const callback of pending) callback()
      } catch (error) {
        throw asReplayError(error, inflateError)
      }
      return !ended && frames.size > 0
    },
    destroy() {
      ended = true
      reader.destroy()
      frames.clear()
    }
  }
}
