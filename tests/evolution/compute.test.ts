import { expect, it } from 'vitest'
import { modesOf, myMatches, totalChecks, trend, type MyMatch } from '../../src/core/evolution/compute'
import { SUMMARY_VERSION, type MatchSummary, type PlayerSummary, type ReplayEntry } from '../../src/shared/library'

const player = (name: string, extra: Partial<PlayerSummary> = {}): PlayerSummary => ({
  name, team: 1, minutes: 10, goals: 1, assists: 0, shots: 2, passes: 20, losses: 10, saves: 0, checks: {}, ...extra
})
const game = (players: PlayerSummary[] | null, extra: Partial<MatchSummary> = {}): MatchSummary => ({
  red: 1, blue: 0, minutes: 10, partial: false, stadium: 'RS', size: 4, players, ...extra
})
const entry = (id: string, day: number, ...matches: MatchSummary[]): ReplayEntry => ({
  id, name: id, addedAt: '', recordedAt: new Date(2026, 0, day).toISOString(),
  summary: { version: SUMMARY_VERSION, stadium: 'RS', matches }
})

it('reúne mis partidas en orden, con las cifras por cada 10 minutos', () => {
  const list = myMatches([
    entry('b', 2, game([player('Luih', { minutes: 5, passes: 20 })])),
    entry('a', 1, game([player('ana')]), game([player('ana'), player('luih ')]))
  ], ['Luih'])
  expect(list.map((m) => [m.entryId, m.match])).toEqual([['a', 1], ['b', 0]])
  expect(list[1]!.values).toMatchObject({ passes: 40, goals: 2 })
})

it('acepta varios nicks míos', () => {
  const list = myMatches([entry('a', 1, game([player('Luih')])), entry('b', 2, game([player('Luih Banned')]))], ['Luih', 'luih banned'])
  expect(list).toHaveLength(2)
})

it('suma mis dos etapas si cambié de equipo', () => {
  const [m] = myMatches([entry('a', 1, game([
    player('Luih', { minutes: 4, passes: 6, checks: { ahead: [1, 2] } }), player('Luih', { team: 2, minutes: 6, passes: 4, checks: { ahead: [1, 1] } })
  ]))], ['Luih'])
  expect(m).toMatchObject({ minutes: 10, values: { passes: 10 }, checks: { ahead: [2, 3] } })
})

it('no adivina si dos jugadores del mismo equipo tienen nicks míos', () => {
  expect(myMatches([entry('a', 1, game([player('Luih'), player('Luih')]))], ['Luih'])).toEqual([])
})

it('deja fuera partidas muy cortas, sin estadísticas o con un resumen antiguo', () => {
  const old: ReplayEntry = { ...entry('c', 3), summary: { stadium: 'RS', matches: [{ red: 1, blue: 0, minutes: 10 }] } as never }
  expect(myMatches([
    entry('a', 1, game([player('Luih', { minutes: 2 })])), entry('b', 2, game(null)), old, { ...entry('d', 4), summary: null }
  ], ['Luih'])).toEqual([])
})

it('un dato no disponible sigue sin estar disponible', () => {
  const [m] = myMatches([entry('a', 1, game([player('Luih', { shots: null, saves: null })]))], ['Luih'])
  expect(m!.values).toMatchObject({ shots: null, saves: null, passes: 20 })
})

it('separa los modos por mapa y tamaño de equipo, el más jugado primero', () => {
  const list = myMatches([
    entry('a', 1, game([player('Luih')], { size: 3 })),
    entry('b', 2, game([player('Luih')]), game([player('Luih')], { stadium: 'x11', size: 10 })),
    entry('c', 3, game([player('Luih')]))
  ], ['Luih'])
  expect(modesOf(list).map((m) => [m.stadium, m.size, m.count])).toEqual([['RS', 4, 2], ['RS', 3, 1], ['x11', 10, 1]])
})

it('no afirma ninguna tendencia con menos de cinco partidas', () => {
  expect(trend([1, 2, 3, 4])).toBeNull()
})

it('distingue subir, bajar y no tener una tendencia clara', () => {
  expect(trend([1, 2, 3, 4, 5])).toBe('up')
  expect(trend([9, 7, 6, 4, 3, 1])).toBe('down')
  expect(trend([5, 1, 4, 2, 6, 3])).toBe('flat')
  expect(trend([2, 2, 2, 2, 2, 2])).toBe('flat')
  expect(trend([0, 0, 0, 0, 5])).toBe('flat')
})

it('suma los errores de todas las partidas', () => {
  const list = [{ checks: { ahead: [1, 3] } }, { checks: { ahead: [2, 2], blockedShot: [0, 4] } }] as unknown as MyMatch[]
  expect(totalChecks(list)).toEqual({ ahead: [3, 5], blockedShot: [0, 4] })
})
