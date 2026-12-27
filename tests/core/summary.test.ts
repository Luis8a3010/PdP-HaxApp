import { expect, it } from 'vitest'
import { longestMatch, summarize, withoutWarmups } from '../../src/core/replay/summary'
import type { Match, ReplayData } from '../../src/core/replay/types'

const match = (minutes: number, red = 0, blue = 0) =>
  ({ startFrame: 0, endFrame: minutes * 3600, red, blue, stadium: { name: 'Classic' } }) as Match

it('resume el mapa y el marcador de cada partida', () => {
  const data = { matches: [match(5, 2, 1)] } as ReplayData
  expect(summarize(data)).toEqual({ stadium: 'Classic', matches: [{ red: 2, blue: 1, minutes: 5 }] })
})

it('resume un replay sin partidas', () => {
  expect(summarize({ matches: [] as Match[] } as ReplayData)).toEqual({ stadium: '', matches: [] })
})

it('omite los calentamientos cortos sin goles', () => {
  const [warmup, quickGoal, real] = [match(0.5), match(0.5, 1), match(10)]
  expect(withoutWarmups([warmup, quickGoal, real])).toEqual([quickGoal, real])
})

it('si todo es corto no oculta nada', () => {
  const only = match(0.5)
  expect(withoutWarmups([only])).toEqual([only])
})

it('elige la partida más larga', () => {
  expect(longestMatch([match(1), match(12), match(3)])).toBe(1)
})
