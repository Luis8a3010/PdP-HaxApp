import type { Match, ReplayData, TeamId } from '../replay/types'

export interface Heatmap { columns: number; rows: number; cells: number[]; width: number; height: number }

const COLUMNS = 24

/** Parte del tiempo en juego que el jugador pasó en cada zona, de izquierda a derecha y de arriba abajo. */
export function heatmap(data: ReplayData, match: Match, player: { ids: number[]; team: TeamId }): Heatmap {
  const { stadium } = match
  // Hay mapas sin fondo definido: se usa el tamaño del estadio.
  const width = stadium.background.width || stadium.width
  const height = stadium.background.height || stadium.height
  const rows = Math.max(1, Math.round((COLUMNS * height) / width))
  const cells = new Array<number>(COLUMNS * rows).fill(0)
  const index = (value: number, half: number, size: number) =>
    Math.min(size - 1, Math.max(0, Math.floor(((value + half) / (2 * half)) * size)))

  let total = 0
  for (const track of data.players.filter((p) => player.ids.includes(p.id))) {
    for (let f = match.startFrame; f <= match.endFrame; f++) {
      if (!data.playing[f] || track.team[f] !== player.team) continue
      const x = track.pos[f * 2]!
      const y = track.pos[f * 2 + 1]!
      if (Number.isNaN(x) || Number.isNaN(y)) continue
      cells[index(y, height, rows) * COLUMNS + index(x, width, COLUMNS)]!++
      total++
    }
  }
  return { columns: COLUMNS, rows, width, height, cells: total ? cells.map((c) => c / total) : cells }
}
