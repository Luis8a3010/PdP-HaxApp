import { useEffect, useMemo, useState } from 'react'
import {
  EVOLUTION_RULES, METRICS, modesOf, myMatches, totalChecks, trend, type Metric, type MyMatch
} from '../../core/evolution/compute'
import type { TipId } from '../../core/tips/compute'
import type { ReplayEntry } from '../../shared/library'
import { formatDate } from '../format'
import { listNicks } from '../nicks'
import type { useLibrary } from '../useLibrary'
import { CHECKS } from './Tips'

const PARTIAL_KEY = 'incluir-incompletas'
const LABELS: Record<Metric, string> = {
  goals: 'Goles', assists: 'Asistencias', shots: 'Tiros', passes: 'Pases', losses: 'Pérdidas', saves: 'Atajadas'
}
const TRENDS = {
  up: 'En aumento', down: 'En descenso', flat: 'Sin una tendencia clara', none: 'Faltan partidas para ver una tendencia'
}
const decimal = (value: number) => value.toFixed(1).replace('.', ',')

interface Props {
  library: ReturnType<typeof useLibrary>
  onOpen(entry: ReplayEntry, match: number): void
  onSettings(): void
}

export function Evolution({ library, onOpen, onSettings }: Props) {
  const { entries, updating, updateSummaries } = library
  const [nicks] = useState(listNicks)
  const [withPartial, setWithPartial] = useState(() => localStorage.getItem(PARTIAL_KEY) === 'si')
  const [chosen, setChosen] = useState('')

  useEffect(() => { if (entries) updateSummaries() }, [entries, updateSummaries])

  const all = useMemo(() => myMatches(entries ?? [], nicks), [entries, nicks])
  const usable = useMemo(() => all.filter((m) => withPartial || !m.partial), [all, withPartial])
  const modes = useMemo(() => modesOf(usable), [usable])
  const mode = modes.find((m) => m.key === chosen) ?? modes[0]
  const list = useMemo(() => usable.filter((m) => m.stadium === mode?.stadium && m.size === mode.size), [usable, mode])
  const partials = all.filter((m) => m.partial).length

  const open = (m: MyMatch) => onOpen(entries!.find((e) => e.id === m.entryId)!, m.match)
  const progress = updating && (
    <p className="notice" role="status">Actualizando partidas guardadas: {updating.done + 1} de {updating.total}</p>
  )

  if (nicks.length === 0) {
    return (
      <>
        {progress}
        <div className="empty">
          <h2>¿Con qué nick juegas?</h2>
          <p>La app lo necesita para encontrarte en tus replays.</p>
          <button className="primary" onClick={onSettings}>Añadir mi nick</button>
        </div>
      </>
    )
  }

  return (
    <>
      {progress}
      <div className="evolution-filters">
        {mode && (
          <label className="picker">
            Mapa y equipos
            <select value={mode.key} onChange={(event) => setChosen(event.target.value)}>
              {modes.map((m) => (
                <option key={m.key} value={m.key}>
                  {m.stadium}, {m.size} contra {m.size} ({m.count} {m.count === 1 ? 'partida' : 'partidas'})
                </option>
              ))}
            </select>
          </label>
        )}
        {partials > 0 && (
          <label className="check">
            <input
              type="checkbox" checked={withPartial}
              onChange={(event) => {
                setWithPartial(event.target.checked)
                localStorage.setItem(PARTIAL_KEY, event.target.checked ? 'si' : 'no')
              }}
            />
            Incluir partidas incompletas ({partials})
          </label>
        )}
      </div>
      {!mode && !updating && (
        <div className="empty">
          <h2>No hay partidas que comparar</h2>
          <p>
            {partials > 0
              ? 'Solo apareces en partidas que el replay no recoge completas. Puedes incluirlas arriba.'
              : `Ningún replay tiene una partida en la que hayas jugado al menos ${EVOLUTION_RULES.minMinutes} minutos con tus nicks.`}
          </p>
          <button onClick={onSettings}>Revisar mis nicks</button>
        </div>
      )}
      {mode && (
        <>
          <p className="muted">Cifras por cada 10 minutos jugados, de la partida más antigua a la más reciente.</p>
          <div className="charts">
            {METRICS.map((metric) => <Chart key={metric} metric={metric} matches={list} onOpen={open} />)}
          </div>
          <Mistakes matches={list} />
          <MatchTable matches={list} onOpen={open} />
        </>
      )}
    </>
  )
}

const WIDTH = 320
const HEIGHT = 84
const EDGE = 8

function Chart({ metric, matches, onOpen }: { metric: Metric; matches: MyMatch[]; onOpen(match: MyMatch): void }) {
  const points = matches.flatMap((match) => {
    const value = match.values[metric]
    return value === null ? [] : [{ match, value }]
  })
  if (points.length === 0) {
    return <section className="chart"><h2>{LABELS[metric]}</h2><p className="muted">No disponible en este mapa.</p></section>
  }
  const minutes = points.reduce((sum, p) => sum + p.match.minutes, 0)
  const mean = points.reduce((sum, p) => sum + p.value * p.match.minutes, 0) / minutes
  const max = Math.max(1, ...points.map((p) => p.value))
  const x = (i: number) => (points.length === 1 ? WIDTH / 2 : EDGE + (i * (WIDTH - 2 * EDGE)) / (points.length - 1))
  const y = (value: number) => HEIGHT - EDGE - (value / max) * (HEIGHT - 2 * EDGE)
  return (
    <section className="chart">
      <h2>{LABELS[metric]}</h2>
      <p><b>{decimal(mean)}</b> de media</p>
      {/* La tabla de partidas da los mismos datos en texto. */}
      <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} aria-hidden>
        <path className="axis" d={`M0 ${y(0)}H${WIDTH}`} />
        <path className="line" d={points.map((p, i) => `${i ? 'L' : 'M'}${x(i)} ${y(p.value)}`).join('')} />
        {points.map(({ match, value }, i) => (
          <g key={i} className="point" onClick={() => onOpen(match)}>
            <circle className="target" cx={x(i)} cy={y(value)} r="12" />
            <circle className="mark" cx={x(i)} cy={y(value)} r="4" />
            <title>{`${formatDate(match.date)}: ${decimal(value)}`}</title>
          </g>
        ))}
      </svg>
      <p className="muted small">{TRENDS[trend(points.map((p) => p.value)) ?? 'none']}</p>
    </section>
  )
}

function Mistakes({ matches }: { matches: MyMatch[] }) {
  const found = Object.entries(totalChecks(matches)).filter(([, [, chances]]) => chances > 0) as [TipId, [number, number]][]
  if (found.length === 0) return null
  return (
    <section>
      <h2>Errores sumando todas estas partidas</h2>
      <table className="listing mistakes" aria-label="Errores acumulados">
        <tbody>
          {found.map(([id, [cases, chances]]) => (
            <tr key={id}>
              <th scope="row">{CHECKS[id]}</th>
              <td>{cases} de {chances}</td>
              <td>{Math.round((cases / chances) * 100)} %</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  )
}

function MatchTable({ matches, onOpen }: { matches: MyMatch[]; onOpen(match: MyMatch): void }) {
  return (
    <section>
      <h2>Mis partidas</h2>
      <table className="listing" aria-label="Mis partidas">
        <thead>
          <tr>
            <th scope="col">Fecha</th><th scope="col">Resultado</th><th scope="col">Minutos</th>
            {METRICS.map((metric) => <th scope="col" key={metric}>{LABELS[metric]}</th>)}
          </tr>
        </thead>
        <tbody>
          {matches.toReversed().map((m) => (
            <tr key={`${m.entryId}:${m.match}`}>
              <th scope="row"><button onClick={() => onOpen(m)}>{formatDate(m.date)}</button></th>
              <td>{m.score.own} - {m.score.rival}{m.partial && ' (incompleta)'}</td>
              <td>{Math.round(m.minutes)}</td>
              {METRICS.map((metric) => <td key={metric}>{m.values[metric] === null ? 'n/d' : decimal(m.values[metric])}</td>)}
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  )
}
