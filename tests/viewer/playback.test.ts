import { beforeEach, expect, it } from 'vitest'
import { createPlayback, type Playback } from '../../src/renderer/viewer/playback'

let playback: Playback
beforeEach(() => {
  playback = createPlayback({ startFrame: 100, endFrame: 10_000 })
  playback.play()
})

it.each([[1, 60], [0.5, 30], [2, 120]] as const)('a %sx avanza %s fotogramas por segundo', (speed, frames) => {
  playback.setSpeed(speed)
  playback.tick(1000)
  expect(playback.frame).toBe(100 + frames)
})

it('no pierde fracciones de fotograma entre ticks', () => {
  for (let i = 0; i < 144; i++) playback.tick(1000 / 144)
  expect(playback.frame).toBeGreaterThanOrEqual(159)
  expect(playback.frame).toBeLessThanOrEqual(160)
})

it('en pausa no avanza', () => {
  playback.pause()
  playback.tick(1000)
  expect(playback.frame).toBe(100)
})

it('muestra un evento desde 5 segundos antes', () => {
  playback.pause()
  playback.goToEvent(1000)
  expect(playback.frame).toBe(700)
  expect(playback.playing).toBe(true)
})

it('no se sale por el principio', () => {
  playback.skip(-5)
  expect(playback.frame).toBe(100)
  playback.goToEvent(150)
  expect(playback.frame).toBe(100)
})

it('se detiene al llegar al final', () => {
  playback.seek(9_990)
  playback.tick(1000)
  expect(playback.frame).toBe(10_000)
  expect(playback.playing).toBe(false)
})

it('al reproducir desde el final vuelve a empezar', () => {
  playback.seek(10_000)
  playback.pause()
  playback.play()
  expect(playback.frame).toBe(100)
})
