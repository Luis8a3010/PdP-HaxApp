import { expect, it } from 'vitest'
import { heatmap } from '../../src/core/stats/heatmap'
import { scene } from '../helpers/scene'

it('reparte el tiempo en juego por zonas, sin pausas y sin salirse de la cancha', () => {
  const { data, match } = scene({
    length: 100, players: { 1: ['ana', 1] }, ball: [[0, 0, 0]], touches: [], paused: [[60, 100]]
  })
  const pos = data.players[0]!.pos
  for (let f = 0; f < 100; f++) pos.set(f < 30 ? [-399, -199] : f < 60 ? [9999, 9999] : [0, 0], f * 2)
  const map = heatmap(data, match, { ids: [1], team: 1 })
  expect(map.cells).toHaveLength(map.columns * map.rows)
  expect(map.cells[0]).toBeCloseTo(0.5)
  expect(map.cells.at(-1)).toBeCloseTo(0.5)
  expect(map.cells.reduce((a, b) => a + b, 0)).toBeCloseTo(1)
})

it('queda vacío si el jugador no llegó a jugar', () => {
  const { data, match } = scene({ players: { 1: ['ana', 0] }, ball: [[0, 0, 0]], touches: [] })
  expect(Math.max(...heatmap(data, match, { ids: [1], team: 1 }).cells)).toBe(0)
})
