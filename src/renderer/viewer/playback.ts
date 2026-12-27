import { FPS } from '../../core/replay/types'

export type Speed = 0.5 | 1 | 2
export const SPEEDS: Speed[] = [0.5, 1, 2]
const LEAD_SECONDS = 5

export interface Playback {
  readonly frame: number
  readonly playing: boolean
  readonly speed: Speed
  play(): void
  pause(): void
  setSpeed(speed: Speed): void
  tick(elapsedMs: number): void
  seek(frame: number): void
  skip(seconds: number): void
  /** Reproduce desde unos segundos antes del evento. */
  goToEvent(frame: number): void
}

export function createPlayback(match: { startFrame: number; endFrame: number }): Playback {
  let position = match.startFrame
  let playing = false
  let speed: Speed = 1

  function seek(frame: number): void {
    position = Math.min(Math.max(frame, match.startFrame), match.endFrame)
  }

  return {
    get frame() { return Math.floor(position + 1e-6) },
    get playing() { return playing },
    get speed() { return speed },
    play() {
      if (position >= match.endFrame) position = match.startFrame
      playing = true
    },
    pause() { playing = false },
    setSpeed(next) { speed = next },
    tick(elapsedMs) {
      if (!playing) return
      seek(position + (elapsedMs / 1000) * FPS * speed)
      if (position >= match.endFrame) playing = false
    },
    seek,
    skip(seconds) { seek(position + seconds * FPS) },
    goToEvent(frame) {
      seek(frame - LEAD_SECONDS * FPS)
      playing = true
    }
  }
}
