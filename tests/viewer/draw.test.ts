import { expect, it } from 'vitest'
import type { Match, PlayerTrack, ReplayData } from '../../src/core/replay/types'
import { drawFrame } from '../../src/renderer/viewer/draw'

function fakeContext() {
  const texts: string[] = []
  const circles: number[][] = []
  const fills: unknown[] = []
  const angles: number[] = []
  const lines: number[][] = []
  const target: Record<string, unknown> = {
    fillText: (text: string) => texts.push(text),
    rotate: (angle: number) => angles.push(angle),
    lineTo: (...args: number[]) => lines.push(args),
    // Como en Chromium, un radio negativo lanza un error.
    arc: (...args: number[]) => { if (args[2]! < 0) throw new RangeError('radio'); circles.push(args) },
    canvas: { width: 800, height: 600 }
  }
  const ctx = new Proxy(target, { get: (t, key) => t[key as string] ?? (() => undefined) })
  Object.defineProperty(target, 'fillStyle', { set: (value) => fills.push(value), get: () => '' })
  return { fills, ctx: ctx as unknown as CanvasRenderingContext2D, texts, circles, lines, angles }
}

const player = (name: string, x: number, team: number): PlayerTrack => ({
  id: 1, name, avatar: [{ frame: 0, value: '7' }],
  pos: new Float32Array([x, 0]), radius: new Float32Array([15]),
  team: new Uint8Array([team]), kicking: new Uint8Array([0])
})

const match: Match = {
  startFrame: 0, endFrame: 0, goals: [], red: 0, blue: 0, partial: false, activeFrames: 1, touches: [], ballCount: 1, ballDamping: 0.99,
  stadium: {
    name: 'Prueba', width: 400, height: 200, segments: [], goals: [], joints: [{ from: 0, to: 1, color: 0xffffff }],
    background: { type: 0, color: 0, width: 0, height: 0, kickOffRadius: 0, cornerRadius: 0 }
  },
  discCount: 2,
  discs: new Float32Array([5, 6, 10, 0xffffff, 1, 1, 3, -1])
}

const data: ReplayData = {
  frameCount: 1, clock: new Float32Array(1), paused: new Uint8Array(1), playing: new Uint8Array(1), matches: [match],
  kits: { red: [], blue: [] },
  players: [player('dentro', 50, 1), player('fuera', NaN, 0)]
}

it('dibuja solo a los jugadores que están en la cancha', () => {
  const { ctx, texts } = fakeContext()
  drawFrame(ctx, data, match, 0, { scale: 1, x: 0, y: 0 })
  expect(texts).toContain('dentro')
  expect(texts).not.toContain('fuera')
})

it('dibuja el balón y deja sin relleno los discos transparentes', () => {
  const { ctx, circles, fills } = fakeContext()
  drawFrame(ctx, data, match, 0, { scale: 1, x: 0, y: 0 })
  expect(circles.some(([x, y, r]) => x === 5 && y === 6 && r === 10)).toBe(true)
  // HaxBall dibuja su borde aunque no tengan color.
  expect(circles.some(([x, y, r]) => x === 1 && y === 1 && r === 3)).toBe(true)
  expect(fills.filter((f) => f === '#ffffff')).toHaveLength(1 + 1 + 1) // balón, dorsal y nick
})

it('une los discos con las líneas móviles del mapa', () => {
  const { ctx, lines } = fakeContext()
  drawFrame(ctx, data, match, 0, { scale: 1, x: 0, y: 0 })
  expect(lines).toContainEqual([1, 1])
})

it('gira las franjas de la camiseta como HaxBall, donde 256 es una vuelta', () => {
  const { ctx, angles } = fakeContext()
  const kits = { red: [{ frame: 0, value: { angle: 64, text: 0, stripes: [0, 1] } }], blue: [] }
  drawFrame(ctx, { ...data, kits }, match, 0, { scale: 1, x: 0, y: 0 })
  expect(angles[0]).toBeCloseTo(Math.PI / 2)
})

it('entiende los colores con canal alfa que guarda HaxBall', () => {
  const { ctx, fills } = fakeContext()
  const kits = { red: [{ frame: 0, value: { angle: 0, text: -1, stripes: [-1741226] } }], blue: [] }
  drawFrame(ctx, { ...data, kits }, match, 0, { scale: 1, x: 0, y: 0 })
  expect(fills).toContain('#e56e56')
  expect(fills).toContain('#ffffff')
})

it('dibuja el balón debajo de los discos que lo decoran', () => {
  const { ctx, circles } = fakeContext()
  drawFrame(ctx, data, match, 0, { scale: 1, x: 0, y: 0 })
  const at = (radius: number) => circles.findIndex(([, , r]) => r === radius)
  expect(at(10)).toBeLessThan(at(3))
})

it('no falla con radios negativos en un archivo extraño', () => {
  const { ctx } = fakeContext()
  const odd = { ...match, discs: new Float32Array([0, 0, -5, 0, 0, 0, -3, 0]) }
  const players = [{ ...player('x', 0, 1), radius: new Float32Array([-15]) }]
  expect(() => drawFrame(ctx, { ...data, players }, odd, 0, { scale: 1, x: 0, y: 0 })).not.toThrow()
})
