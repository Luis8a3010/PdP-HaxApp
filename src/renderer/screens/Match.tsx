import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import { longestMatch, matchMinutes, withoutWarmups } from '../../core/replay/summary'
import { DISC_STRIDE, type Goal, type Match, type ReplayData } from '../../core/replay/types'
import type { ReplayEntry } from '../../shared/library'
import { useReplay } from '../useReplay'
import { fitCamera, followCamera } from '../viewer/camera'
import { drawFrame } from '../viewer/draw'
import { createPlayback, SPEEDS } from '../viewer/playback'

const formatClock = (seconds: number) => {
  const total = Math.floor(seconds)
  return `${String(Math.floor(total / 60)).padStart(2, '0')}:${String(total % 60).padStart(2, '0')}`
}

export function MatchScreen({ entry, onBack }: { entry: ReplayEntry; onBack(): void }) {
  const replay = useReplay(entry.id)
  return (
    <div className="match">
      <header>
        <button onClick={onBack}>Volver a partidas</button>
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
      {replay.data && <Matches data={replay.data} />}
    </div>
  )
}

function Matches({ data }: { data: ReplayData }) {
  const matches = useMemo(() => withoutWarmups(data.matches), [data])
  const [index, setIndex] = useState(() => longestMatch(matches))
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
      if (event.key === ' ' && (target.tagName === 'BUTTON' || event.repeat)) return
      if (event.key === 'ArrowLeft') playback.skip(-5)
      else if (event.key === 'ArrowRight') playback.skip(5)
      else if (event.key === ' ') playback.playing ? playback.pause() : playback.play()
      else return
      event.preventDefault()
    }
    // Tras un clic, el botón suelta el foco para que el espacio siga siendo la pausa.
    function onClick(event: MouseEvent): void {
      if (event.detail > 0) (document.activeElement as HTMLElement | null)?.blur()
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
  const goalLabel = (goal: Goal) =>
    `Gol ${goal.team === 1 ? 'rojo' : 'azul'}, ${goal.red} - ${goal.blue}, ${formatClock(data.clock[goal.frame]!)}`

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
          {match.goals.map((goal) => (
            <button
              key={goal.frame} tabIndex={-1} aria-hidden title={goalLabel(goal)}
              className={goal.team === 1 ? 'marker red' : 'marker blue'}
              style={{ '--at': (goal.frame - match.startFrame) / length } as CSSProperties}
              onClick={() => playback.goToEvent(goal.frame)}
            />
          ))}
        </div>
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
        <h2 id="goles">Goles</h2>
        {match.goals.length === 0 && <p className="muted">No hubo goles.</p>}
        <ul aria-labelledby="goles">
          {match.goals.map((goal) => (
            <li key={goal.frame}>
              <button aria-label={goalLabel(goal)} onClick={() => playback.goToEvent(goal.frame)}>
                <span>{formatClock(data.clock[goal.frame]!)}</span>
                <b className={goal.team === 1 ? 'red' : 'blue'}>{goal.team === 1 ? 'Rojo' : 'Azul'}</b>
                <span>{goal.red} - {goal.blue}</span>
              </button>
            </li>
          ))}
        </ul>
        {match.partial && <p className="muted">El replay no incluye la partida completa.</p>}
      </aside>
    </div>
  )
}
