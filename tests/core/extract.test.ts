import { describe, expect, it } from 'vitest'
import { openReplay } from '../../src/core/replay/engine'
import { extractReplay } from '../../src/core/replay/extract'
import { DISC_STRIDE, FPS, type ReplayData } from '../../src/core/replay/types'
import { realReplay } from '../helpers/replays'

const cases = [
  { file: 'HBReplay-2026-05-02-21h32m.hbr2', goals: [2, 1, 2, 2, 1] },
  { file: 'HBReplay-2024-09-07-20h29m.hbr2', goals: [2, 2, 2, 2, 2, 1, 2, 1, 2, 1, 2, 2, 2], cutAtEnd: true },
  { file: 'HBReplay-2026-06-07-20h47m.hbr2', goals: [1, 1, 1], maxPlayers: 22 },
  { file: 'MrHOST_2026-07-10T02-02-02-711.hbr2', goals: [2, 2, 2, 2, 1, 2, 2, 1, 1] }
]

function playersAt(data: ReplayData, frame: number): number {
  return data.players.filter((p) => p.team[frame] !== 0).length
}

for (const { file, goals, maxPlayers, cutAtEnd } of cases) {
  const bytes = realReplay(file)
  describe.skipIf(!bytes)(file, () => {
    const progress: number[] = []
    const started = performance.now()
    const data = bytes ? extractReplay(bytes, { onProgress: (r) => progress.push(r) }) : (null as never)
    const elapsed = performance.now() - started

    it('encuentra los goles y quién los marca', () => {
      expect(data.matches.flatMap((m) => m.goals.map((g) => g.team))).toEqual(goals)
    })

    it('sube el marcador de uno en uno', () => {
      for (const match of data.matches) {
        match.goals.forEach((goal, i) => {
          const before = match.goals[i - 1]
          if (!before) return
          expect(goal.red + goal.blue).toBe(before.red + before.blue + 1)
          expect(goal.team === 1 ? goal.red - before.red : goal.blue - before.blue).toBe(1)
        })
        const last = match.goals.at(-1)
        if (last) expect([match.red, match.blue]).toEqual([last.red, last.blue])
      }
    })

    it('deja NaN solo a quien no está en la cancha', () => {
      for (const player of data.players) {
        for (let f = 0; f < data.frameCount; f++) {
          if (Number.isNaN(player.pos[f * 2]!) !== (player.team[f] === 0)) {
            throw new Error(`${player.id} en el fotograma ${f}`)
          }
        }
      }
    })

    it('tiene balón en todos los fotogramas de cada partida', () => {
      for (const m of data.matches) {
        expect(m.endFrame).toBeGreaterThan(m.startFrame)
        expect(m.discs.length).toBe((m.endFrame - m.startFrame + 1) * m.discCount * DISC_STRIDE)
        for (let i = 0; i < m.discs.length; i += m.discCount * DISC_STRIDE) {
          if (!Number.isFinite(m.discs[i]!) || !(m.discs[i + 2]! > 0)) throw new Error(`sin balón en ${i}`)
        }
      }
    })

    it('marca como parcial solo lo que falta por un extremo', () => {
      // Las demás empiezan en el saque inicial y acaban con un ganador o al pararlas la sala.
      const last = data.matches.length - 1
      data.matches.forEach((m, i) => expect(m.partial).toBe(i === last && !!cutAtEnd))
    })

    it('no mezcla el final de una partida con el inicio de la siguiente', () => {
      data.matches.forEach((m, i) => {
        const next = data.matches[i + 1]
        if (next) expect(m.endFrame).toBeLessThan(next.startFrame)
        if (m.goals.length) expect(data.clock[m.endFrame]).toBeGreaterThan(0)
      })
    })

    it('todos los jugadores llevan avatar o número', () => {
      for (const p of data.players) {
        expect(p.avatar.length).toBeGreaterThan(0)
        expect(p.avatar.every((a) => a.value !== '')).toBe(true)
      }
    })

    it('registra los toques en orden, de jugadores que están en la cancha', () => {
      const tracks = new Map(data.players.map((p) => [p.id, p]))
      for (const m of data.matches) {
        if (m.activeFrames > 3600) expect(m.touches.length).toBeGreaterThan(30)
        m.touches.forEach((t, i) => {
          expect(t.frame).toBeGreaterThanOrEqual(m.touches[i - 1]?.frame ?? m.startFrame)
          expect(t.frame).toBeLessThanOrEqual(m.endFrame)
          expect(tracks.get(t.player)!.team[t.frame]).not.toBe(0)
        })
        expect(m.ballCount).toBe(1)
      }
    })

    it('agrupa los contactos seguidos del mismo jugador', () => {
      for (const m of data.matches) {
        m.touches.forEach((t, i) => {
          const before = m.touches[i - 1]
          if (t.kind === 'contact' && before?.kind === 'contact' && before.player === t.player) {
            expect(t.frame - before.frame).toBeGreaterThan(6)
          }
        })
      }
    })

    it('no hay toques entre un gol y el saque', () => {
      for (const m of data.matches) {
        for (const g of m.goals) {
          expect(m.touches.filter((t) => t.frame > g.frame + 1 && t.frame < g.frame + 120)).toEqual([])
        }
      }
    })

    it('las líneas móviles apuntan a discos del mapa', () => {
      for (const m of data.matches) {
        for (const j of m.stadium.joints) {
          expect(j.from).toBeLessThan(m.discCount)
          expect(j.to).toBeLessThan(m.discCount)
        }
      }
    })

    it('informa del progreso sin retroceder', () => {
      expect(progress).toEqual([...progress].sort((a, b) => a - b))
      expect(progress.at(-1)).toBe(1)
      expect(progress.length).toBeLessThan(200)
    })

    it('termina en menos de 15 segundos', () => expect(elapsed).toBeLessThan(15_000))

    if (maxPlayers) {
      it(`ve a los ${maxPlayers} jugadores a la vez`, () => {
        let max = 0
        for (let f = 0; f < data.frameCount; f += 30) max = Math.max(max, playersAt(data, f))
        expect(max).toBe(maxPlayers)
      })
    }
  })
}

const empty = realReplay('HBReplay-2024-03-23-21h14m.hbr2')
it.skipIf(!empty)('un replay sin partidas da una lista vacía', () => {
  expect(extractReplay(empty!).matches).toEqual([])
})

const substitutions = realReplay('HBReplay-2024-03-29-20h50m.hbr2')
describe.skipIf(!substitutions)('cambios durante una pausa', () => {
  it('muestra en cada fotograma a quienes están en la cancha', () => {
    const data = extractReplay(substitutions!)
    const live = new Map<number, string>()
    const engine = openReplay(substitutions!, {})
    const { reader } = engine
    do {
      if (!reader.gameState) continue
      const ids = reader.state.players.filter((p) => p.disc).map((p) => p.id).sort((a, b) => a - b)
      live.set(reader.getCurrentFrameNo(), ids.join())
    } while (engine.advance(1000 / FPS))
    let wrong = 0
    for (const m of data.matches) {
      for (let f = m.startFrame; f <= m.endFrame; f++) {
        if (!data.paused[f] || !live.has(f)) continue
        const shown = data.players.filter((p) => p.team[f]).map((p) => p.id).sort((a, b) => a - b).join()
        if (shown !== live.get(f)) wrong++
      }
    }
    // El fotograma exacto del cambio puede caer a un lado u otro.
    expect(wrong).toBeLessThan(20)
  })

  it('no cuenta las pausas como tiempo jugado', () => {
    for (const m of extractReplay(substitutions!).matches) {
      expect(m.activeFrames).toBeLessThanOrEqual(m.endFrame - m.startFrame + 1)
    }
    const longest = Math.max(...extractReplay(substitutions!).matches.map((m) => m.activeFrames))
    expect(longest / 3600).toBeLessThan(15)
  })
})

const wholeMatch = realReplay('HBReplay-2026-05-08-22h23m.hbr2')
it.skipIf(!wholeMatch)('una partida grabada desde el saque hasta el final está completa', () => {
  const { matches } = extractReplay(wholeMatch!)
  expect(matches[0]).toMatchObject({ partial: false, red: 0, blue: 3 })
})

const cut = realReplay('HBReplay-2026-05-08-22h48m.hbr2')
it.skipIf(!cut)('una partida cortada sin ganador sigue incompleta', () => {
  expect(extractReplay(cut!).matches.at(-1)!.partial).toBe(true)
})
