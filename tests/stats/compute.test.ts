import { expect, it } from 'vitest'
import { computeStats, type MatchStats } from '../../src/core/stats/compute'
import { scene } from '../helpers/scene'

type Available = Extract<MatchStats, { available: true }>
const stats = (s: Parameters<typeof scene>[0]): Available => {
  const { data, match } = scene(s)
  const result = computeStats(data, match)
  if (!result.available) throw new Error(result.reason)
  return result
}
const row = (s: Available, name: string, team?: number) =>
  s.players.find((p) => p.name === name && (!team || p.team === team))!
const count = (s: Available, type: string) => s.events.filter((e) => e.type === type).length

const four = { 1: ['ana', 1], 2: ['beto', 1], 3: ['caro', 2], 4: ['dani', 2] } as const
const players = four as unknown as Parameters<typeof scene>[0]['players']

it('un pase es una patada que recibe un compañero', () => {
  const s = stats({ players, ball: [[0, 0, 0], [10, 0, 0], [60, -50, 100]], touches: [[10, 1], [60, 2, 'contact']] })
  expect(row(s, 'ana')).toMatchObject({ passes: 1, losses: 0, touches: 1 })
  expect(s.events).toMatchObject([{ type: 'pass', frame: 10 }])
})

it('un roce sin patada no es un pase', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [[10, 1, 'contact'], [60, 2, 'contact']] })
  expect(row(s, 'ana').passes).toBe(0)
})

it('el choque del mismo jugador justo tras su patada no anula el pase', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [[10, 1], [12, 1, 'contact'], [60, 2, 'contact']] })
  expect(row(s, 'ana').passes).toBe(1)
})

it('pierde el balón quien lo tocó por última vez si el rival lo conserva', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [[10, 1], [60, 3, 'contact'], [120, 3]] })
  expect(row(s, 'ana')).toMatchObject({ passes: 0, losses: 1 })
  expect(s.events).toMatchObject([{ type: 'loss', frame: 60 }])
})

it('un rebote que vuelve enseguida al equipo no es una pérdida', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [[10, 1], [60, 3, 'contact'], [75, 2, 'contact']] })
  expect(row(s, 'ana')).toMatchObject({ passes: 0, losses: 0 })
  expect(row(s, 'caro').losses).toBe(0)
})

it('una pausa no convierte un rebote en pérdida', () => {
  const s = stats({
    players, ball: [[0, 0, 0]], touches: [[10, 1], [60, 3, 'contact'], [175, 2, 'contact']], paused: [[65, 165]]
  })
  expect(row(s, 'ana').losses).toBe(0)
})

it('un tiro a puerta que toca un rival es una atajada, no una pérdida', () => {
  const s = stats({
    players, ball: [[0, 200, 0], [10, 200, 0], [40, 380, 0], [41, 380, 0]], touches: [[10, 1], [40, 3, 'contact'], [90, 3]]
  })
  expect(row(s, 'ana')).toMatchObject({ shots: 1, onTarget: 1, losses: 0 })
  expect(row(s, 'caro').saves).toBe(1)
})

it('un tiro que pasa cerca del poste cuenta, pero no va a puerta', () => {
  const s = stats({ players, ball: [[0, 200, 0], [10, 200, 0], [50, 400, 80]], touches: [[10, 1]] })
  expect(row(s, 'ana')).toMatchObject({ shots: 1, onTarget: 0 })
})

it('no es tiro si va muy desviado, no llega o sale del campo propio', () => {
  const kick = (x: number, dx: number, dy: number) =>
    stats({ players, ball: [[0, x, 0], [10, x, 0], [50, x + dx, dy]], touches: [[10, 1]] }).teams.red.shots
  expect(kick(200, 200, 0)).toBe(1)
  expect(kick(200, 200, 160)).toBe(0)
  expect(kick(200, 20, 0)).toBe(0)
  expect(kick(-100, 300, 0)).toBe(0)
  expect(kick(200, -200, 0)).toBe(0)
})

it('un envío hacia la portería que recibe un compañero es un pase', () => {
  const s = stats({ players, ball: [[0, 200, 0], [10, 200, 0], [40, 350, 0]], touches: [[10, 1], [40, 2, 'contact']] })
  expect(row(s, 'ana')).toMatchObject({ shots: 0, passes: 1 })
})

it('da el gol al último que tocó y la asistencia al compañero anterior', () => {
  const s = stats({
    players, ball: [[0, 200, 100], [40, 200, 0], [70, 400, 0]], goals: [[70, 1]], touches: [[10, 1], [38, 2, 'contact'], [40, 2]]
  })
  expect(row(s, 'beto')).toMatchObject({ goals: 1, shots: 1, onTarget: 1 })
  expect(row(s, 'ana')).toMatchObject({ assists: 1, goals: 0 })
  expect(count(s, 'shot')).toBe(1)
  const goal = s.events.find((e) => e.type === 'goal')!
  expect(s.players[goal.player]!.name).toBe('beto')
  expect(s.players[goal.assist!]!.name).toBe('ana')
})

it('un rebote en un rival no anula la asistencia', () => {
  const s = stats({
    players, ball: [[0, 200, 0]], goals: [[70, 1]], touches: [[10, 1], [20, 3, 'contact'], [40, 2]]
  })
  expect(row(s, 'ana')).toMatchObject({ assists: 1, passes: 0 })
})

it('tras un rebote se conserva la asistencia del pase anterior', () => {
  const s = stats({
    players, ball: [[0, 200, 0]], goals: [[90, 1]], touches: [[10, 1], [30, 2], [50, 3, 'contact'], [70, 2]]
  })
  expect(row(s, 'ana').assists).toBe(1)
})

it('no hay asistencia si el rival llegó a conservar el balón', () => {
  const s = stats({
    players, ball: [[0, 200, 0]], goals: [[100, 1]], touches: [[10, 1], [20, 3, 'contact'], [40, 3], [70, 2]]
  })
  expect(row(s, 'ana').assists).toBe(0)
})

it('un gol sin trayectoria de tiro también cuenta como tiro a puerta', () => {
  const s = stats({ players, ball: [[0, 390, 0]], goals: [[50, 1]], touches: [[40, 1, 'contact']] })
  expect(row(s, 'ana')).toMatchObject({ goals: 1, shots: 1, onTarget: 1 })
})

it('el gol tras el toque de un rival es en propia y no suma al que marca', () => {
  const s = stats({ players, ball: [[0, 380, 0]], goals: [[60, 1]], touches: [[50, 3]] })
  expect(row(s, 'caro')).toMatchObject({ ownGoals: 1, goals: 0, shots: 0 })
  expect(s.events.find((e) => e.type === 'goal')).toMatchObject({ own: true, team: 1 })
})

it('un tiro a puerta que roza un rival y entra es del que tiró, sin atajada', () => {
  const s = stats({
    players, ball: [[0, 200, 0], [10, 200, 0], [40, 400, 0]], goals: [[40, 1]], touches: [[10, 1], [36, 3, 'contact']]
  })
  expect(row(s, 'ana')).toMatchObject({ goals: 1, shots: 1 })
  expect(row(s, 'caro')).toMatchObject({ saves: 0, ownGoals: 0 })
})

it('un gol sin toques conocidos no se atribuye a nadie', () => {
  const s = stats({ players, ball: [[0, 380, 0]], goals: [[60, 1]], touches: [] })
  expect(s.events).toEqual([])
  expect(s.teams.red.goals).toBe(1)
})

it('un saque corta la jugada: ni pase ni pérdida entre antes y después', () => {
  const s = stats({
    players, ball: [[0, 0, 0], [30, 0, 190], [31, 50, 200]], dead: [[31, 100]], touches: [[10, 1], [90, 2], [99, 2], [150, 3, 'contact'], [190, 3]]
  })
  expect(row(s, 'ana')).toMatchObject({ passes: 0, losses: 0 })
  expect(row(s, 'beto').losses).toBe(0)
})

it('un saque que recibe un compañero es un pase', () => {
  const s = stats({ players, ball: [[0, 0, 200]], dead: [[0, 100]], touches: [[99, 1], [130, 2, 'contact']] })
  expect(row(s, 'ana').passes).toBe(1)
})

it('un salto del balón corta la jugada aunque no cambie de color', () => {
  const s = stats({ players, ball: [[0, 0, 0], [30, 0, 0], [31, 200, 100]], touches: [[10, 1], [60, 2, 'contact']] })
  expect(row(s, 'ana').passes).toBe(0)
})

it('ignora el color si el mapa lo usa para otra cosa', () => {
  const { data, match } = scene({ players, ball: [[0, 0, 0]], touches: [[10, 1], [60, 2, 'contact']] })
  for (let f = 0; f < 300; f++) match.discs[f * 4 + 3] = Math.floor(f / 5) % 3
  const s = computeStats(data, match) as Available
  expect(row(s, 'ana').passes).toBe(1)
})

it('reparte la posesión por el último toque, sin saques ni pausas', () => {
  const s = stats({
    length: 400, players, ball: [[0, 0, 0]], touches: [[0, 1], [100, 3], [250, 3]], paused: [[120, 170]], dead: [[200, 250]]
  })
  // Rojo: 0-100. Azul: 100-120, 170-200 y 250-400.
  expect(s.teams.red.possession).toBeCloseTo(100 / 300, 2)
  expect(s.teams.blue.possession).toBeCloseTo(200 / 300, 2)
})

it('sin toques no hay posesión que mostrar', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [] })
  expect(s.teams.red.possession).toBeNull()
  expect(s.teams.blue.possession).toBeNull()
})

it('separa al jugador que cambia de equipo y une al que vuelve a entrar', () => {
  const s = stats({
    players: { 1: ['ana', [[0, 1], [100, 2]]], 2: ['beto', [[0, 1], [50, 0]]], 5: ['beto', [[0, 0], [200, 1]]] },
    ball: [[0, 0, 0]], touches: [[10, 1], [150, 1], [250, 5]]
  })
  expect(row(s, 'ana', 1)).toMatchObject({ touches: 1, minutes: 100 / 3600 })
  expect(row(s, 'ana', 2)).toMatchObject({ touches: 1, minutes: 200 / 3600 })
  expect(s.players.filter((p) => p.name === 'beto')).toHaveLength(1)
  expect(row(s, 'beto')).toMatchObject({ touches: 1, minutes: 150 / 3600 })
})

it('no junta a dos jugadores con el mismo nick a la vez', () => {
  const s = stats({ players: { 1: ['ana', 1], 2: ['ana', 1] }, ball: [[0, 0, 0]], touches: [[10, 1], [60, 2, 'contact']] })
  expect(s.players).toHaveLength(2)
  expect(s.players.map((p) => p.passes).sort()).toEqual([0, 1])
})

it('sin porterías no inventa tiros ni atajadas', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [[10, 1], [60, 2]], noGoals: true })
  expect(s.teams.red).toMatchObject({ shots: null, onTarget: null, saves: null, passes: 1 })
  expect(row(s, 'ana').shots).toBeNull()
})

it('con varios balones avisa de que no hay estadísticas', () => {
  const { data, match } = scene({ players, ball: [[0, 0, 0]], touches: [], match: { ballCount: 2 } })
  expect(computeStats(data, match)).toEqual({ available: false, reason: expect.stringContaining('balón') })
})

it('los totales del equipo son la suma de sus jugadores', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [[10, 1], [60, 2], [120, 3], [180, 4], [240, 3]] })
  expect(s.teams.red).toMatchObject({ passes: 1, losses: 1 })
  expect(s.teams.blue).toMatchObject({ passes: 2, losses: 0 })
})

it('desviar el balón con el cuerpo no es ganarlo ni perderlo', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [[10, 3], [60, 1, 'contact'], [130, 3, 'contact'], [190, 3]] })
  expect(s.events.filter((e) => e.type === 'loss')).toEqual([])
})

it('despejar de una patada sí le quita el balón al rival', () => {
  const s = stats({ players, ball: [[0, 0, 0]], touches: [[10, 3], [60, 1], [130, 3, 'contact']] })
  expect(row(s, 'caro').losses).toBe(1)
})
