import { useState, type DragEvent, type ReactNode } from 'react'
import type { ReplayEntry, ReplaySummary } from '../../shared/library'
import { formatDate } from '../format'
import type { useLibrary } from '../useLibrary'

interface Props {
  library: ReturnType<typeof useLibrary>
  nav: ReactNode
  onOpen(entry: ReplayEntry): void
}

export function Library({ library, nav, onOpen }: Props) {
  const { entries, importing, errors, notes, importFiles, dismissErrors, dismissNotes } = library
  const [dragging, setDragging] = useState(false)

  function onDrop(event: DragEvent): void {
    event.preventDefault()
    setDragging(false)
    importFiles([...event.dataTransfer.files])
  }

  return (
    <main
      className={dragging ? 'library dragging' : 'library'}
      onDragOver={(event) => { event.preventDefault(); setDragging(true) }}
      onDragLeave={(event) => { if (!event.currentTarget.contains(event.relatedTarget as Node)) setDragging(false) }}
      onDrop={onDrop}
    >
      <header>
        {nav}
        <h1 className="visually-hidden">Partidas</h1>
        <label className="button primary">
          Abrir replays
          <input
            type="file" accept=".hbr2" multiple className="visually-hidden"
            onChange={(event) => { importFiles([...(event.target.files ?? [])]); event.target.value = '' }}
          />
        </label>
      </header>

      {importing && (
        <p className="notice" role="status">Leyendo replay {importing.done + 1} de {importing.total}</p>
      )}
      {errors.length > 0 && (
        <div className="notice error" role="alert">
          <ul>{errors.map((error, i) => <li key={i}>{error}</li>)}</ul>
          <button onClick={dismissErrors}>Cerrar aviso</button>
        </div>
      )}

      {notes.length > 0 && (
        <div className="notice" role="note">
          <ul>
            {notes.length > 3
              ? <li>{notes.length} replays ya estaban en la biblioteca</li>
              : notes.map((note, i) => <li key={i}>{note}</li>)}
          </ul>
          <button onClick={dismissNotes}>Cerrar aviso</button>
        </div>
      )}

      {entries?.length === 0 && !importing && (
        <div className="empty">
          <h2>Arrastra aquí tus archivos .hbr2</h2>
          <p>Los replays se guardan solo en este equipo.</p>
        </div>
      )}
      {entries && entries.length > 0 && (
        <ul className="replays" aria-label="Replays">
          {entries.map((entry) => (
            <li key={entry.id}>
              <button onClick={() => onOpen(entry)}>
                <span className="name">{entry.name}</span>
                <time dateTime={entry.recordedAt}>{formatDate(entry.recordedAt)}</time>
                <span className="stadium">{entry.summary?.stadium}</span>
                <Result summary={entry.summary} />
              </button>
            </li>
          ))}
        </ul>
      )}
      {dragging && <div className="drop-hint" aria-hidden>Suelta para añadir</div>}
    </main>
  )
}

function Result({ summary }: { summary: ReplaySummary | null }) {
  if (!summary) return <span className="result muted">Sin analizar</span>
  if (summary.matches.length === 0) return <span className="result muted">Sin partidas</span>
  return (
    <span className="result">
      {summary.matches.map((m, i) => (
        <span key={i} className="score"><b className="red">{m.red}</b> - <b className="blue">{m.blue}</b></span>
      ))}
    </span>
  )
}
