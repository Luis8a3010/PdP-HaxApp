import { memo, useMemo } from 'react'
import type { Match, ReplayData } from '../../core/replay/types'
import { computeTips, type TipId } from '../../core/tips/compute'
import { formatClock } from '../format'
import { forgetNick, rememberNick } from '../nicks'
import type { Stats } from './Stats'

export const CHECKS: Record<TipId, string> = {
  ahead: 'Goles recibidos estando por delante del balón',
  dangerousLoss: 'Pérdidas cerca de tu portería que acabaron en tiro o gol',
  blockedShot: 'Tiros con la portería tapada',
  crowding: 'Ataques rivales pegado a un compañero',
  freeTeammate: 'Pérdidas con un compañero libre'
}

interface Props {
  data: ReplayData
  match: Match
  stats: Stats
  me: number | null
  onChooseMe(player: number | null): void
  onGo(frame: number): void
}

export const Tips = memo(function Tips({ data, match, stats, me, onChooseMe, onGo }: Props) {
  const result = useMemo(() => (me === null ? null : computeTips(data, match, stats, me)), [data, match, stats, me])

  function choose(value: string): void {
    const player = value === '' ? null : Number(value)
    // En esta partida solo puedes ser uno: se olvidan los demás nicks que aparecen en ella.
    for (const { name } of stats.players) forgetNick(name)
    if (player !== null) rememberNick(stats.players[player]!.name)
    onChooseMe(player)
  }

  const moments = (frames: number[]) => (
    <div className="moments">
      {frames.map((frame) => <button key={frame} onClick={() => onGo(frame)}>{formatClock(data.clock[frame]!)}</button>)}
    </div>
  )

  return (
    <>
      <label className="picker">
        ¿Quién eres?
        <select value={me ?? ''} onChange={(event) => choose(event.target.value)}>
          <option value="">Nadie</option>
          {stats.players.map((player, i) => player.minutes > 0 && (
            <option key={i} value={i}>{player.name} ({player.team === 1 ? 'rojo' : 'azul'})</option>
          ))}
        </select>
      </label>
      {!result && <p className="muted">Elige tu nick para ver qué puedes mejorar. La app lo recordará.</p>}
      {result && result.tips.length === 0 && (
        <p>No hay consejos en esta partida: ningún error se repitió lo suficiente.</p>
      )}
      {result && result.tips.length > 0 && (
        <ul aria-label="Consejos" className="tips">
          {result.tips.map((tip) => (
            <li key={tip.id}>
              <h2>{tip.title}</h2>
              <p>{tip.advice}</p>
              {moments(tip.moments)}
            </li>
          ))}
        </ul>
      )}
      {result && (
        <details>
          <summary>Qué se revisó</summary>
          {result.checks.map((check) => (
            <div key={check.id} className="checked">
              <span>{CHECKS[check.id]}</span>
              <b>{check.chances === 0 ? 'Ninguna ocasión' : `${check.cases} de ${check.chances}`}</b>
              {check.cases > 0 && !result.tips.some((t) => t.id === check.id) && moments(check.moments)}
            </div>
          ))}
        </details>
      )}
    </>
  )
})
