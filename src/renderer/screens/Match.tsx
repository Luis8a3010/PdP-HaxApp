import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import { longestMatch, matchMinutes, withoutWarmups } from '../../core/replay/summary'
import { DISC_STRIDE, type Goal, type Match, type ReplayData } from '../../core/replay/types'
import { computeStats, type EventType } from '../../core/stats/compute'
import type { ReplayEntry } from '../../shared/library'
import { formatClock } from '../format'
import { findMe } from '../nicks'
import { useReplay } from '../useReplay'
import { fitCamera, followCamera } from '../viewer/camera'
import { drawFrame } from '../viewer/draw'
import { createPlayback, SPEEDS } from '../viewer/playback'
import { EVENT_FILTERS, eventLabel, Players, Plays, Summary } from './Stats'
import { Tips } from './Tips'

type Tab = 'summary' | 'players' | 'plays' | 'tips'
const TABS: { id: Tab; label: string }[] = [
  { id: 'summary', label: 'Resumen' }, { id: 'players', label: 'Jugadores' }, { id: 'plays', label: 'Jugadas' },
  { id: 'tips', label: 'Consejos' }
]

interface Props {
  entry: ReplayEntry
  /** Partida que se abre. Si falta, la más larga. */
  match?: number
  backLabel: string
  onBack(): void
}

export function MatchScreen({ entry, match, backLabel, onBack }: Props) {
  const replay = useReplay(entry.id)
  return (
    <div className="match">
      <header>
        <button onClick={onBack}>{backLabel}</button>
        <h1>{entry.name}</h1>
      </header>
      {replay.status === 'loading' && (
        <div className="empty">
          <label>Analizando el replay <progress value={replay.progress} /></label>
        </div>
      )}
      {replay.status === 'error' && (
        <div className="empty" role="alert"><h2>No se pudo leer este replay</h2><p>{replay.error}</p></div>
      )}
      {replay.data && <Matches data={replay.data} initial={match} />}
    </div>
  )
}

function Matches({ data, initial }: { data: ReplayData; initial?: number }) {
  const matches = useMemo(() => withoutWarmups(data.matches), [data])
  const [index, setIndex] = useState(() => initial ?? longestMatch(matches))
  const match = matches[index]
  if (!match) return <div className="empty"><h2>Este replay no contiene ninguna partida</h2></div>

  return (
    <>
      {matches.length > 1 && (
        <label className="picker">
          Partida
          <select value={index} onChange={(event) => setIndex(Number(event.target.value))}>
            {matches.map((m, i) => (
              <option key={i} value={i}>
                {i + 1}: {m.red} - {m.blue}, {Math.round(matchMinutes(m))} min{m.partial ? ' (incompleta)' : ''}
              </option>
            ))}
          </select>
        </label>
      )}
      <Viewer key={index} data={data} match={match} />
    </>
  )
}

function scoreAt(match: Match, frame: number): { red: number; blue: number } {
  const last = match.goals.findLast((g) => g.frame <= frame)
  if (last) return last
  // Una partida incompleta puede empezar con el marcador ya movido.
  const first = match.goals[0]
  if (!first) return match
  return { red: first.red - (first.team === 1 ? 1 : 0), blue: first.blue - (first.team === 2 ? 1 : 0) }
}

function Viewer({ data, match }: { data: ReplayData; match: Match }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const playback = useMemo(() => createPlayback(match), [match])
  const [follow, setFollow] = useState(false)
  const [tab, setTab] = useState<Tab>('summary')
  const [selected, setSelected] = useState<number | null>(null)
  const [types, setTypes] = useState<EventType[]>(['goal', 'shot', 'loss'])
  const stats = useMemo(() => computeStats(data, match), [data, match])
  const available = stats.available ? stats : null
  const [me, setMe] = useState(() => (stats.available ? findMe(stats.players) : null))
  const hasShots = !!available && available.teams.red.shots !== null
  const events = useMemo(() => (available?.events ?? []).filter((e) =>
    types.includes(e.type) && (selected === null || e.player === selected || e.assist === selected)
  ), [available, types, selected])
  // Sin estadísticas, la línea de tiempo muestra al menos los goles.
  const markers = useMemo(() => (available
    ? events.map((e) => ({ type: e.type, team: e.team, frame: e.frame, label: eventLabel(e, available, data.clock) }))
    : match.goals.map((g) => ({ type: 'goal', team: g.team, frame: g.frame, label: `Gol, ${g.red} - ${g.blue}` }))
  ), [available, events, match, data])
  const [view, setView] = useState({ frame: playback.frame, playing: false, speed: playback.speed })

  useEffect(() => {
    const element = canvas.current!
    const ctx = element.getContext('2d', { alpha: false })!
    let last = performance.now()
    let drawn = -1
    let request = 0

    function loop(now: number): void {
      // Primero se pide el siguiente: un fallo al dibujar no congela el visor.
      request = requestAnimationFrame(loop)
      // Tras una pausa larga del sistema no se salta media partida.
      playback.tick(Math.min(now - last, 250))
      last = now
      const width = Math.round(element.clientWidth * devicePixelRatio)
      const height = Math.round(element.clientHeight * devicePixelRatio)
      const resized = element.width !== width || element.height !== height
      if (resized) { element.width = width; element.height = height }
      const { frame, playing, speed } = playback
      if (resized || frame !== drawn) {
        drawn = frame
        const ball = (frame - match.startFrame) * match.discCount * DISC_STRIDE
        const camera = follow
          ? followCamera(match.stadium, { x: match.discs[ball]!, y: match.discs[ball + 1]! }, width, height)
          : fitCamera(match.stadium, width, height)
        drawFrame(ctx, data, match, frame, camera)
      }
      setView((v) => (v.frame === frame && v.playing === playing && v.speed === speed ? v : { frame, playing, speed }))
    }
    request = requestAnimationFrame(loop)
    return () => cancelAnimationFrame(request)
  }, [data, match, playback, follow])

  useEffect(() => {
    function onKey(event: KeyboardEvent): void {
      const target = event.target as HTMLElement
      if (target.tagName === 'SELECT') return
      if (event.key === ' ' && (target.matches('button, summary, [type=checkbox]') || event.repeat)) return
      if (event.key === 'ArrowLeft') playback.skip(-5)
      else if (event.key === 'ArrowRight') playback.skip(5)
      else if (event.key === ' ') playback.playing ? playback.pause() : playback.play()
      else return
      event.preventDefault()
    }
    // Tras un clic, el botón suelta el foco para que el espacio siga siendo la pausa.
    function onClick(event: MouseEvent): void {
      const active = document.activeElement as HTMLElement | null
      // Un desplegable se cerraría al perder el foco.
      if (event.detail > 0 && active?.tagName !== 'SELECT') active?.blur()
    }
    window.addEventListener('keydown', onKey)
    window.addEventListener('click', onClick)
    return () => {
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('click', onClick)
    }
  }, [playback])

  const score = scoreAt(match, view.frame)
  const clock = formatClock(data.clock[view.frame]!)
  const length = match.endFrame - match.startFrame
  const goalLabel = (goal: Goal, author?: string, own?: boolean) =>
    `Gol ${goal.team === 1 ? 'rojo' : 'azul'}${author ? ` de ${author}${own ? ' en propia' : ''}` : ''}, ` +
    `${goal.red} - ${goal.blue}, ${formatClock(data.clock[goal.frame]!)}`
  const toggle = (type: EventType) =>
    setTypes((list) => (list.includes(type) ? list.filter((t) => t !== type) : [...list, type]))

  return (
    <div className="viewer">
      <section className="stage" aria-label="Repetición">
        <div className="scoreboard">
          <b className="red" aria-label="Rojo">{score.red}</b>
          <span role="timer">{clock}</span>
          {data.paused[view.frame] === 1 && <span className="paused">Pausa</span>}
          <b className="blue" aria-label="Azul">{score.blue}</b>
        </div>
        <canvas ref={canvas} aria-label={`Cancha de ${match.stadium.name}`} role="img" />
        <div className="timeline">
          <input
            type="range" aria-label="Momento de la partida" aria-valuetext={clock}
            min={match.startFrame} max={match.endFrame} value={view.frame}
            onChange={(event) => playback.seek(Number(event.target.value))}
          />
          {markers.map((event, i) => (
            <button
              key={i} tabIndex={-1} aria-hidden title={event.label}
              className={`marker ${event.type} ${event.team === 1 ? 'red' : 'blue'}`}
              style={{ '--at': (event.frame - match.startFrame) / length } as CSSProperties}
              onClick={() => playback.goToEvent(event.frame)}
            />
          ))}
        </div>
        {available && (
          <div className="filters">
            <div role="group" aria-label="Jugadas en la línea de tiempo">
              {EVENT_FILTERS.filter(({ type }) => hasShots || (type !== 'shot' && type !== 'save')).map(({ type, label }) => (
                <button key={type} aria-pressed={types.includes(type)} onClick={() => toggle(type)}>{label}</button>
              ))}
            </div>
            <select
              aria-label="Jugador" value={selected ?? ''}
              onChange={(event) => setSelected(event.target.value === '' ? null : Number(event.target.value))}
            >
              <option value="">Todos los jugadores</option>
              {available.players.map((player, i) => (
                <option key={i} value={i}>{player.name} ({player.team === 1 ? 'rojo' : 'azul'})</option>
              ))}
            </select>
          </div>
        )}
        <div className="controls">
          <button onClick={() => playback.skip(-5)}>Atrás 5 s</button>
          <button className="primary" onClick={() => (playback.playing ? playback.pause() : playback.play())}>
            {view.playing ? 'Pausar' : 'Reproducir'}
          </button>
          <button onClick={() => playback.skip(5)}>Adelante 5 s</button>
          <button className="follow" aria-pressed={follow} onClick={() => setFollow(!follow)}>Seguir el balón</button>
          <div role="group" aria-label="Velocidad" className="speeds">
            {SPEEDS.map((speed) => (
              <button key={speed} aria-pressed={view.speed === speed} onClick={() => playback.setSpeed(speed)}>
                {speed}x
              </button>
            ))}
          </div>
        </div>
      </section>
      <aside>
        <div role="group" aria-label="Análisis" className="tabs">
          {TABS.map(({ id, label }) => (
            <button key={id} aria-pressed={tab === id} onClick={() => setTab(id)}>{label}</button>
          ))}
        </div>
        {!stats.available && <p className="muted">{stats.reason}</p>}
        {available && tab === 'players' && (
          <Players data={data} match={match} stats={available} selected={selected} onSelect={setSelected} />
        )}
        {available && tab === 'plays' && (
          <Plays events={events} stats={available} clock={data.clock} onGo={playback.goToEvent} />
        )}
        {available && tab === 'tips' && (
          <Tips data={data} match={match} stats={available} me={me} onChooseMe={setMe} onGo={playback.goToEvent} />
        )}
        {tab === 'summary' && (
          <>
            {available && <Summary stats={available} />}
            <h2 id="goles">Goles</h2>
            {match.goals.length === 0 && <p className="muted">No hubo goles.</p>}
            <ul aria-labelledby="goles" className="plays">
              {match.goals.map((goal) => {
                const event = available?.events.find((e) => e.type === 'goal' && e.frame === goal.frame)
                const author = event && available!.players[event.player]!.name
                return (
                  <li key={goal.frame}>
                    <button aria-label={goalLabel(goal, author, event?.own)} onClick={() => playback.goToEvent(goal.frame)}>
                      <span>{formatClock(data.clock[goal.frame]!)}</span>
                      <span className="who">
                        <i className={`dot ${goal.team === 1 ? 'red' : 'blue'}`} />
                        {author ?? (goal.team === 1 ? 'Rojo' : 'Azul')}{event?.own && ' (en propia)'}
                      </span>
                      <span>{goal.red} - {goal.blue}</span>
                      {event?.assist !== undefined && (
                        <span className="what">Asistencia de {available!.players[event.assist]!.name}</span>
                      )}
                    </button>
                  </li>
                )
              })}
            </ul>
          </>
        )}
        {match.partial && <p className="muted">El replay no incluye la partida completa.</p>}
      </aside>
    </div>
  )
}
