export const FPS = 60
/** Valores guardados por disco y fotograma: x, y, radio y color. */
export const DISC_STRIDE = 4

export type TeamId = 1 | 2

export interface Change<T> { frame: number; value: T }

export interface Kit { angle: number; text: number; stripes: number[] }

export interface PlayerTrack {
  id: number
  name: string
  avatar: Change<string>[]
  /** x, y por fotograma. `NaN` si el jugador no está en la cancha. */
  pos: Float32Array
  radius: Float32Array
  /** 0 si no está en la cancha, 1 rojo, 2 azul. */
  team: Uint8Array
  kicking: Uint8Array
}

export interface Goal { frame: number; team: TeamId; red: number; blue: number }

export interface Touch { frame: number; player: number; kind: 'kick' | 'contact' }

export interface StadiumShape {
  name: string
  width: number
  height: number
  background: {
    type: number
    color: number
    width: number
    height: number
    kickOffRadius: number
    cornerRadius: number
  }
  /** Con `arc`, el tramo va de (x0, y0) a (x1, y1) en sentido horario en pantalla. */
  segments: { x0: number; y0: number; x1: number; y1: number; color: number; arc: { x: number; y: number; radius: number } | null }[]
  /** Líneas entre dos discos del mapa, que se mueven con ellos. */
  joints: { from: number; to: number; color: number }[]
  goals: { x0: number; y0: number; x1: number; y1: number; team: number }[]
}

export interface Match {
  startFrame: number
  endFrame: number
  goals: Goal[]
  /** Toques al balón en juego. Los contactos seguidos de un jugador cuentan como uno. */
  touches: Touch[]
  red: number
  blue: number
  /** Fotogramas en juego, sin contar las pausas. */
  activeFrames: number
  /** Falta el principio o el final de la partida. */
  partial: boolean
  stadium: StadiumShape
  /** Discos del mapa que pueden marcar gol. */
  ballCount: number
  /** Fracción de velocidad que conserva el balón en cada fotograma. */
  ballDamping: number
  discCount: number
  /** Discos del mapa por fotograma desde `startFrame`. El disco 0 es el balón. */
  discs: Float32Array
}

export interface ReplayData {
  frameCount: number
  players: PlayerTrack[]
  /** Segundos de partida por fotograma. */
  clock: Float32Array
  paused: Uint8Array
  /** 1 entre el saque y el gol, sin pausas. */
  playing: Uint8Array
  kits: { red: Change<Kit>[]; blue: Change<Kit>[] }
  matches: Match[]
}
