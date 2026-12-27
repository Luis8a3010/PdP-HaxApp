import { expect, it } from 'vitest'
import { longestMatch, summarize, withoutWarmups } from '../../src/core/replay/summary'
import type { Match, ReplayData } from '../../src/core/replay/types'
import { isDetailed, SUMMARY_VERSION } from '../../src/shared/library'
import { scene } from '../helpers/scene'

const match = (minutes: number, red = 0, blue = 0) =>
  ({ activeFrames: minutes * 3600, red, blue, stadium: { name: 'Classic' } }) as Match

it('resume cada partida con las estadísticas y los errores de sus jugadores', () => {
  const { data } = scene({
    length: 3600 * 2, players: { 1: ['ana', 1], 2: ['beto', 1], 3: ['caro', 2], 4: ['dani', 2] },
    ball: [[0, 0, 0]], touches: [[10, 1], [60, 2, 'contact'], [100, 2], [150, 3, 'contact'], [200, 3]]
  })
  const summary = summarize(data)
  expect(summary).toMatchObject({ version: SUMMARY_VERSION, stadium: 'Prueba' })
  expect(summary.matches).toHaveLength(1)
  expect(summary.matches[0]).toMatchObject({ red: 0, blue: 0, minutes: 2, partial: false, stadium: 'Prueba', size: 2 })
  expect(summary.matches[0]!.players).toHaveLength(4)
  expect(summary.matches[0]!.players![0]).toMatchObject({ name: 'ana', team: 1, minutes: 2, passes: 1, losses: 0 })
  expect(summary.matches[0]!.players![1]!.checks.freeTeammate).toEqual([0, 1])
  expect(isDetailed(JSON.parse(JSON.stringify(summary)))).toBe(true)
})

it('resume un mapa sin estadísticas disponibles', () => {
  const { data } = scene({ length: 3700, players: { 1: ['ana', 1] }, ball: [[0, 0, 0]], touches: [], match: { ballCount: 2 } })
  const summary = summarize(data)
  expect(summary.matches[0]).toMatchObject({ players: null })
  expect(isDetailed(summary)).toBe(true)
})

it('resume un replay sin partidas', () => {
  expect(summarize({ matches: [] as Match[] } as ReplayData)).toEqual({ version: SUMMARY_VERSION, stadium: '', matches: [] })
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
