import { memo, useMemo, useState } from 'react'
import type { Match, ReplayData } from '../../core/replay/types'
import type { EventType, MatchStats, PlayerStats, StatEvent, TeamStats } from '../../core/stats/compute'
import { heatmap } from '../../core/stats/heatmap'
import { formatClock } from '../format'

export type Stats = Extract<MatchStats, { available: true }>

const teamName = (team: number) => (team === 1 ? 'Rojo' : 'Azul')
const teamClass = (team: number) => (team === 1 ? 'red' : 'blue')

export const EVENT_FILTERS: { type: EventType; label: string }[] = [
  { type: 'goal', label: 'Goles' },
  { type: 'shot', label: 'Tiros' },
  { type: 'loss', label: 'Pérdidas' },
  { type: 'save', label: 'Atajadas' },
  { type: 'pass', label: 'Pases' }
]

function eventText(event: StatEvent, stats: Stats): string {
  switch (event.type) {
    case 'goal': {
      if (event.own) return 'Gol en propia'
      return event.assist === undefined ? 'Gol' : `Gol, asistencia de ${stats.players[event.assist]!.name}`
    }
    case 'shot': return event.onTarget ? 'Tiro a puerta' : 'Tiro desviado'
    case 'loss': return 'Pérdida'
    case 'save': return 'Atajada'
    case 'pass': return 'Pase'
  }
}

export function eventLabel(event: StatEvent, stats: Stats, clock: Float32Array): string {
  return `${formatClock(clock[event.frame]!)}, ${stats.players[event.player]!.name}: ${eventText(event, stats)}`
}

const ROWS: { label: string; value(team: TeamStats): number | null }[] = [
  { label: 'Posesión', value: (t) => t.possession },
  { label: 'Tiros', value: (t) => t.shots },
  { label: 'Tiros a puerta', value: (t) => t.onTarget },
  { label: 'Pases', value: (t) => t.passes },
  { label: 'Pérdidas', value: (t) => t.losses },
  { label: 'Atajadas', value: (t) => t.saves }
]

export const Summary = memo(function Summary({ stats }: { stats: Stats }) {
  const { red, blue } = stats.teams
  const cell = (label: string, value: number | null, other: number | null) => {
    if (value === null) return 'n/d'
    // El azul completa al rojo para que el redondeo siempre sume 100.
    if (label === 'Posesión') return `${other === null ? Math.round(value * 100) : 100 - Math.round(other * 100)} %`
    return value
  }
  return (
    <>
      <table className="compare" aria-label="Comparación entre equipos">
        <thead>
          <tr><th scope="col">Rojo</th><td /><th scope="col">Azul</th></tr>
        </thead>
        <tbody>
          {ROWS.map(({ label, value }) => {
            const a = value(red)
            const b = value(blue)
            return (
              <tr key={label}>
                <td>{cell(label, a, null)}</td>
                <th scope="row">
                  {label}
                  {a !== null && b !== null && a + b > 0 && (
                    <span className="split" aria-hidden>
                      <i className="red" style={{ flexGrow: a }} /><i className="blue" style={{ flexGrow: b }} />
                    </span>
                  )}
                </th>
                <td>{cell(label, b, a)}</td>
              </tr>
            )
          })}
        </tbody>
      </table>
      {red.shots === null && <p className="muted">Sin tiros ni atajadas: este mapa no tiene dos porterías reconocibles.</p>}
    </>
  )
})

const COLUMNS: { key: 'goals' | 'assists' | 'shots' | 'passes' | 'losses' | 'saves'; short: string; label: string }[] = [
  { key: 'goals', short: 'G', label: 'Goles' },
  { key: 'assists', short: 'A', label: 'Asistencias' },
  { key: 'shots', short: 'T', label: 'Tiros' },
  { key: 'passes', short: 'P', label: 'Pases' },
  { key: 'losses', short: 'Pé', label: 'Pérdidas' },
  { key: 'saves', short: 'At', label: 'Atajadas' }
]

interface PlayersProps {
  data: ReplayData
  match: Match
  stats: Stats
  selected: number | null
  onSelect(player: number | null): void
}

export const Players = memo(function Players({ data, match, stats, selected, onSelect }: PlayersProps) {
  const [rate, setRate] = useState(false)
  const rows = stats.players.map((player, index) => ({ player, index }))
    .filter(({ player }) => player.minutes > 0 || player.touches > 0)
    .sort((a, b) => a.player.team - b.player.team || b.player.minutes - a.player.minutes)
  const show = (player: PlayerStats, value: number | null) => {
    if (value === null) return 'n/d'
    if (!rate) return value
    // Con menos de un minuto la cifra saldría disparada.
    return player.minutes < 1 ? '-' : ((value / player.minutes) * 10).toFixed(1).replace('.', ',')
  }
  return (
    <>
      <label className="check">
        <input type="checkbox" checked={rate} onChange={(event) => setRate(event.target.checked)} />
        Por cada 10 minutos jugados
      </label>
      <table className="players" aria-label="Estadísticas por jugador">
        <thead>
          <tr>
            <th scope="col">Jugador</th>
            <th scope="col"><abbr title="Minutos jugados">Min</abbr></th>
            {COLUMNS.map((c) => <th scope="col" key={c.key}><abbr title={c.label}>{c.short}</abbr></th>)}
          </tr>
        </thead>
        <tbody>
          {rows.map(({ player, index }) => (
            <tr key={index} className={selected === index ? 'selected' : undefined}>
              <th scope="row">
                <button
                  aria-pressed={selected === index} title={`${player.name}, equipo ${teamName(player.team).toLowerCase()}`}
                  onClick={() => onSelect(selected === index ? null : index)}
                >
                  <i className={`dot ${teamClass(player.team)}`} />
                  <span className="visually-hidden">{teamName(player.team)}: </span>
                  {player.name}
                </button>
              </th>
              <td>{Math.round(player.minutes)}</td>
              {COLUMNS.map((c) => <td key={c.key} className={c.key}>{show(player, player[c.key])}</td>)}
            </tr>
          ))}
        </tbody>
      </table>
      <p className="muted small">
        {COLUMNS.map((c) => `${c.short}: ${c.label.toLowerCase()}`).join(', ')}.
      </p>
      {selected === null
        ? <p className="muted">Elige un jugador para ver por dónde se movió y sus jugadas.</p>
        : <HeatmapView data={data} match={match} player={stats.players[selected]!} />}
    </>
  )
})

function HeatmapView({ data, match, player }: { data: ReplayData; match: Match; player: PlayerStats }) {
  const map = useMemo(() => heatmap(data, match, player), [data, match, player])
  const max = Math.max(...map.cells)
  const target = match.stadium.goals.find((g) => g.team !== player.team && g.team !== 0)
  const width = map.width * 2
  const height = map.height * 2
  const w = width / map.columns
  const h = height / map.rows
  if (max === 0) return <p className="muted">{player.name} no llegó a jugar con el balón en juego.</p>
  return (
    <figure>
      <figcaption>
        <b>{player.name}</b>
        {target && <span className="muted"> ataca hacia la {target.x0 > 0 ? 'derecha' : 'izquierda'}</span>}
      </figcaption>
      <svg viewBox={`0 0 ${width} ${height}`} role="img" aria-label={`Mapa de calor de ${player.name}`}>
        <rect className="pitch" width={width} height={height} />
        {map.cells.map((share, i) => share > 0 && (
          <rect
            key={i} className="heat" x={(i % map.columns) * w} y={Math.floor(i / map.columns) * h} width={w} height={h}
            style={{ opacity: Math.sqrt(share / max) }}
          >
            <title>{`${(share * 100).toFixed(1).replace('.', ',')} % del tiempo`}</title>
          </rect>
        ))}
        <path className="lines" d={`M${width / 2} 0V${height}`} />
        <circle className="lines" cx={width / 2} cy={height / 2} r={match.stadium.background.kickOffRadius} />
        {match.stadium.goals.map((g, i) => (
          <path key={i} className="lines goal" d={`M${g.x0 + map.width} ${g.y0 + map.height}L${g.x1 + map.width} ${g.y1 + map.height}`} />
        ))}
      </svg>
      <p className="muted small">Cuanto más claro, más tiempo pasó en esa zona.</p>
    </figure>
  )
}

interface PlaysProps { events: StatEvent[]; stats: Stats; clock: Float32Array; onGo(frame: number): void }

export const Plays = memo(function Plays({ events, stats, clock, onGo }: PlaysProps) {
  if (events.length === 0) return <p className="muted">No hay jugadas con estos filtros.</p>
  return (
    <ul aria-label="Jugadas" className="plays">
      {events.map((event, i) => {
        const player = stats.players[event.player]!
        return (
          <li key={i}>
            <button onClick={() => onGo(event.frame)} aria-label={eventLabel(event, stats, clock)}>
              <span>{formatClock(clock[event.frame]!)}</span>
              <span className="who"><i className={`dot ${teamClass(player.team)}`} />{player.name}</span>
              <span className="what">{eventText(event, stats)}</span>
            </button>
          </li>
        )
      })}
    </ul>
  )
})
