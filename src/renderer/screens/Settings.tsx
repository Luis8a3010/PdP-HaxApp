import { useMemo, useState, type FormEvent } from 'react'
import { isDetailed, type ReplayEntry } from '../../shared/library'
import { forgetNick, listNicks, rememberNick, suggestNicks } from '../nicks'

export function Settings({ entries }: { entries: ReplayEntry[] }) {
  const [nicks, setNicks] = useState(listNicks)
  const [draft, setDraft] = useState('')
  const suggestions = useMemo(() => {
    const names = entries.flatMap((e) =>
      (isDetailed(e.summary) ? e.summary.matches.flatMap((m) => (m.players ?? []).map((p) => p.name)) : []))
    return suggestNicks(names, nicks)
  }, [entries, nicks])

  function add(nick: string): void {
    rememberNick(nick)
    setNicks(listNicks())
  }
  function submit(event: FormEvent): void {
    event.preventDefault()
    add(draft)
    setDraft('')
  }

  return (
    <section className="settings">
      <h2>Tus nicks</h2>
      <p className="muted">
        Sirven para reconocerte en cada replay. Escríbelos como aparecen en la partida; da igual usar mayúsculas o minúsculas.
      </p>
      {nicks.length > 0 && (
        <ul aria-label="Mis nicks" className="nicks">
          {nicks.map((nick) => (
            <li key={nick}>
              <span>{nick}</span>
              <button aria-label={`Quitar ${nick}`} onClick={() => { forgetNick(nick); setNicks(listNicks()) }}>Quitar</button>
            </li>
          ))}
        </ul>
      )}
      <form onSubmit={submit}>
        <label>Nick <input value={draft} maxLength={40} onChange={(event) => setDraft(event.target.value)} /></label>
        <button className="primary" disabled={draft.trim() === ''}>Añadir</button>
      </form>
      {suggestions.length > 0 && (
        <>
          <h2>¿También eres alguno de estos?</h2>
          <div className="moments">
            {suggestions.map((nick) => <button key={nick} onClick={() => add(nick)}>Añadir {nick}</button>)}
          </div>
        </>
      )}
    </section>
  )
}
