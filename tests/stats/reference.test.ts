import { describe, expect, it } from 'vitest'
import { openReplay } from '../../src/core/replay/engine'
import { extractReplay } from '../../src/core/replay/extract'
import { FPS } from '../../src/core/replay/types'
import { computeStats } from '../../src/core/stats/compute'
import { realReplay } from '../helpers/replays'

/**
 * Autores del gol según el bot de la sala; vacío si el mensaje no es de gol.
 * En un tiro desviado nombra a dos: quien tiró y el rival que lo desvió.
 */
function announced(text: string): string[] {
  const patterns = [
    /^⚽ GOAL!.*Scorer: (.*?)(?: \(Assist: | \| )/,
    /^⚽ GOAL!.*(?:OG: |Own Goal by )(.*?) \| /,
    /^GOL! 🟥.*⚽(.*?)(?: \(Asistencia: .*\))?$/u,
    /^Autogol! .*?🕒\S+? ?\p{Extended_Pictographic}(.*?)(?: \((?:Asistencia|Assist): .*\))?$/u
  ]
  return patterns.flatMap((p) => p.exec(text)?.[1]?.trim() ?? [])
}

// Los bots son una referencia independiente: anuncian el autor de cada gol en el chat.
for (const name of ['HBReplay-2026-05-02-21h32m', 'HBReplay-2026-05-08-22h48m', 'HBReplay-2024-05-07-20h49m']) {
  const bytes = realReplay(`${name}.hbr2`)
  describe.skipIf(!bytes)(name, () => {
    it('atribuye los goles a quien anuncia el bot', () => {
      const bot: { frame: number; names: string[] }[] = []
      const engine = openReplay(bytes!, {
        onAnnouncement: (text) => {
          const names = announced(text)
          if (names.length > 0) bot.push({ frame: engine.reader.getCurrentFrameNo(), names })
        }
      })
      while (engine.advance(1000 / FPS)) { /* hasta el final */ }

      const data = extractReplay(bytes!)
      const mine = data.matches.flatMap((match) => {
        const stats = computeStats(data, match)
        if (!stats.available) return []
        return stats.events.filter((e) => e.type === 'goal')
          .map((e) => ({ frame: e.frame, name: stats.players[e.player]!.name.trim() }))
      })
      const near = (frame: number) => mine.find((g) => Math.abs(g.frame - frame) < 90)?.name
      expect(bot.length).toBeGreaterThan(1)
      for (const goal of bot) expect(goal.names).toContain(near(goal.frame))
    }, 20_000)
  })
}
