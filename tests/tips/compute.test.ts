import { expect, it } from 'vitest'
import type { Touch } from '../../src/core/replay/types'
import { computeStats } from '../../src/core/stats/compute'
import { computeTips, type TipId } from '../../src/core/tips/compute'
import { scene } from '../helpers/scene'

type Scene = Parameters<typeof scene>[0]
type Touches = [frame: number, player: number, kind?: Touch['kind']][]

/** Analiza a "yo", el jugador 1, del equipo rojo: defiende la portería de la izquierda. */
function tips(s: Omit<Scene, 'players'> & { players?: Scene['players'] }) {
  const { data, match } = scene({ players: { 1: ['yo', 1], 2: ['beto', 1], 3: ['caro', 2], 4: ['dani', 2] }, ...s })
  const stats = computeStats(data, match)
  if (!stats.available) throw new Error(stats.reason)
  return computeTips(data, match, stats, stats.players.findIndex((p) => p.name === 'yo'))
}
const check = (s: Parameters<typeof tips>[0], id: TipId) => tips(s).checks.find((c) => c.id === id)

const REPEATS = [0, 300, 600]
/** Repite la misma jugada tres veces, con el balón recolocado entre una y otra. */
const thrice = <T extends [number, ...unknown[]]>(list: T[]) =>
  REPEATS.flatMap((start) => list.map(([frame, ...rest]) => [frame + start, ...rest] as unknown as T))

// Gol rival: caro remata a 200 de la portería roja.
const conceded = {
  length: 900,
  ball: thrice<[number, number, number]>([[0, -200, 0], [100, -200, 0], [130, -400, 0], [299, -400, 0]]),
  touches: thrice<Touches[number]>([[100, 3]]),
  goals: thrice<[number, 2]>([[130, 2]])
}

it('avisa si estabas por delante del balón en los goles recibidos', () => {
  const { tips: list } = tips({ ...conceded, at: { 1: [100, 0], 2: [-350, 0] } })
  expect(list.map((t) => t.id)).toEqual(['ahead'])
  expect(list[0]).toMatchObject({ cases: 3, chances: 3, conceded: 3, moments: [100, 400, 700] })
  expect(list[0]!.title).toBe('Quedaste por delante del balón en 3 de 3 goles recibidos')
})

it('no avisa si estabas entre el balón y tu portería', () => {
  expect(check({ ...conceded, at: { 1: [-350, 0], 2: [100, 0] } }, 'ahead')).toMatchObject({ cases: 0, chances: 3 })
})

it('solo cuenta los goles recibidos mientras jugabas', () => {
  const players: Scene['players'] = { 1: ['yo', [[0, 1], [350, 0]]], 3: ['caro', 2] }
  expect(check({ ...conceded, players, at: { 1: [100, 0] } }, 'ahead')).toMatchObject({ cases: 1, chances: 1 })
})

it('en equipos grandes no exige que los delanteros estén detrás del balón', () => {
  const players: Scene['players'] = { 1: ['yo', 1], 3: ['caro', 2] }
  for (let i = 0; i < 9; i++) { players[10 + i] = [`r${i}`, 1]; players[30 + i] = [`a${i}`, 2] }
  expect(check({ ...conceded, players, at: { 1: [100, 0] } }, 'ahead')).toBeUndefined()
})

// "yo" pierde el balón junto a su portería y caro tira a los dos segundos.
const lost = (shot: boolean) => ({
  length: 900,
  ball: thrice<[number, number, number]>([[0, -300, 100], [140, -300, 100], ...(shot ? [[180, -400, 0], [299, -400, 0]] as [number, number, number][] : [])]),
  touches: thrice<Touches[number]>([[10, 1], [60, 3, 'contact'], [140, 3]])
})

it('avisa de las pérdidas cerca de tu portería que acaban en tiro', () => {
  const found = check(lost(true), 'dangerousLoss')!
  expect(found).toMatchObject({ cases: 3, chances: 3, moments: [60, 360, 660] })
})

it('una pérdida atrás sin consecuencias cuenta como ocasión, no como caso', () => {
  expect(check(lost(false), 'dangerousLoss')).toMatchObject({ cases: 0, chances: 3 })
})

const shots = {
  length: 900,
  ball: thrice<[number, number, number]>([[0, 200, 0], [100, 200, 0], [140, 400, 0], [299, 400, 0]]),
  touches: thrice<Touches[number]>([[100, 1]])
}

it('avisa si tiras con un rival tapando la portería', () => {
  expect(check({ ...shots, at: { 1: [180, 0], 3: [260, 0] } }, 'blockedShot')).toMatchObject({ cases: 3, chances: 3 })
})

it('un portero en la línea o un rival a un lado no tapan la portería', () => {
  expect(check({ ...shots, at: { 1: [180, 0], 3: [390, 0], 4: [260, 150] } }, 'blockedShot')).toMatchObject({ cases: 0, chances: 3 })
})

it('un rival detrás del balón no tapa la portería', () => {
  expect(check({ ...shots, at: { 1: [180, 0], 3: [160, 0] } }, 'blockedShot')).toMatchObject({ cases: 0 })
})

const defending = { length: 900, ball: [[0, -100, 0]] as Scene['ball'], touches: [[0, 3], [250, 2], [300, 3], [550, 2], [600, 3]] as Touches }

it('avisa si te pegas a un compañero mientras ataca el rival, una vez por ataque', () => {
  const found = check({ ...defending, at: { 1: [-200, 0], 2: [-200, 40] } }, 'crowding')!
  expect(found).toMatchObject({ cases: 3, chances: 3, moments: [0, 300, 600] })
})

it('no avisa si estás separado, si es un cruce breve o si juegas solo', () => {
  expect(check({ ...defending, at: { 1: [-200, 0], 2: [-200, 190] } }, 'crowding')).toMatchObject({ cases: 0, chances: 3 })
  expect(check({ ...defending, at: { 1: [-200, 0], 2: [[0, -200, 190], [100, -200, 40], [130, -200, 190]] } }, 'crowding'))
    .toMatchObject({ cases: 0 })
  expect(check({ ...defending, players: { 1: ['yo', 1], 3: ['caro', 2] } }, 'crowding')).toBeUndefined()
})

const turnovers = {
  length: 900, ball: [[0, 0, 0]] as Scene['ball'],
  touches: thrice<Touches[number]>([[10, 1], [60, 3, 'contact'], [150, 3]])
}

it('avisa de las pérdidas con un compañero libre y enlaza el momento de decidir', () => {
  const found = check({ ...turnovers, at: { 1: [-20, 0], 2: [-200, 100], 3: [60, 0], 4: [300, 0] } }, 'freeTeammate')!
  expect(found).toMatchObject({ cases: 3, chances: 3, moments: [10, 310, 610] })
})

it('un compañero marcado o con la línea de pase cortada no está libre', () => {
  expect(check({ ...turnovers, at: { 2: [-200, 100], 3: [-200, 140], 4: [300, 0] } }, 'freeTeammate')).toMatchObject({ cases: 0, chances: 3 })
  expect(check({ ...turnovers, at: { 2: [-300, 0], 3: [-130, 0], 4: [300, 0] } }, 'freeTeammate')).toMatchObject({ cases: 0 })
})

it('con menos de tres casos no hay consejo', () => {
  const { tips: list, checks } = tips({
    ...conceded, goals: conceded.goals.slice(0, 2), touches: conceded.touches.slice(0, 2), at: { 1: [100, 0] }
  })
  expect(checks.find((c) => c.id === 'ahead')).toMatchObject({ cases: 2 })
  expect(list).toEqual([])
})

it('tres casos entre muchas ocasiones no justifican un consejo', () => {
  const touches: Touches = []
  for (let f = 0; f < 6000; f += 200) touches.push([f + 10, 1], [f + 60, 3, 'contact'], [f + 150, 3])
  const near: [number, number, number][] = [[0, -200, 100], [600, -200, 0]]
  // Solo en las tres primeras pérdidas el compañero está libre; después lo marcan.
  const { tips: list, checks } = tips({
    length: 6000, ball: [[0, 0, 0]], touches, at: { 1: [-20, 0], 2: near, 3: [60, 0], 4: [[0, 300, 0], [600, -200, 30]] }
  })
  expect(checks.find((c) => c.id === 'freeTeammate')).toMatchObject({ cases: 3, chances: 30 })
  expect(list.map((t) => t.id)).not.toContain('freeTeammate')
})

it('muestra tres como máximo y primero los que acabaron en gol', () => {
  const { tips: list } = tips({
    length: 900,
    ball: conceded.ball,
    touches: thrice<Touches[number]>([[5, 1], [40, 3, 'contact'], [100, 3]]),
    goals: conceded.goals,
    at: { 1: [100, 0], 2: [100, 40], 3: [-190, 0], 4: [300, 0] }
  })
  expect(list.length).toBeLessThanOrEqual(3)
  expect(list.length).toBeGreaterThan(1)
  const order = list.map((t) => t.conceded)
  expect(order).toEqual([...order].sort((a, b) => b - a))
})

it('sin porterías solo revisa lo que no depende de ellas', () => {
  const { checks } = tips({ ...turnovers, noGoals: true })
  expect(checks.map((c) => c.id).sort()).toEqual(['crowding', 'freeTeammate'])
})

it('defender junto a la portería no es quedarse por delante, aunque el balón esté algo más cerca', () => {
  expect(check({ ...conceded, at: { 1: [-160, 30] } }, 'ahead')).toMatchObject({ cases: 0, chances: 3 })
})

it('cubrir cada uno a un rival distinto no es pegarse', () => {
  const at: Scene['at'] = { 1: [-200, 0], 2: [-200, 60], 3: [-200, -50], 4: [-200, 110] }
  expect(check({ ...defending, at }, 'crowding')).toMatchObject({ cases: 0, chances: 3 })
})

it('juntarse con el balón cerca de la portería propia es normal', () => {
  expect(check({ ...defending, ball: [[0, -300, 0]], at: { 1: [-200, 0], 2: [-200, 40] } }, 'crowding')?.cases).toBe(0)
})

it('un rival a dos cuerpos de la línea de pase la corta', () => {
  expect(check({ ...turnovers, at: { 2: [-300, 0], 3: [-130, 60], 4: [300, 0] } }, 'freeTeammate')).toMatchObject({ cases: 0 })
})
