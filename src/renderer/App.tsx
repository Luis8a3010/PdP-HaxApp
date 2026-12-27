import { useState } from 'react'
import type { ReplayEntry } from '../shared/library'
import { Evolution } from './screens/Evolution'
import { Library } from './screens/Library'
import { MatchScreen } from './screens/Match'
import { Settings } from './screens/Settings'
import { useLibrary } from './useLibrary'

type Screen = 'library' | 'evolution' | 'settings'
const SCREENS: { id: Screen; label: string }[] = [
  { id: 'library', label: 'Partidas' }, { id: 'evolution', label: 'Evolución' }, { id: 'settings', label: 'Ajustes' }
]

export function App() {
  const library = useLibrary()
  const [screen, setScreen] = useState<Screen>('library')
  const [open, setOpen] = useState<{ entry: ReplayEntry; match?: number } | null>(null)

  if (open) {
    return (
      <MatchScreen
        entry={open.entry} match={open.match} backLabel={screen === 'evolution' ? 'Volver a evolución' : 'Volver a partidas'}
        onBack={() => { setOpen(null); void library.refresh() }}
      />
    )
  }
  const nav = (
    <nav aria-label="Secciones">
      {SCREENS.map(({ id, label }) => (
        <button key={id} aria-current={screen === id ? 'page' : undefined} onClick={() => setScreen(id)}>{label}</button>
      ))}
    </nav>
  )
  if (screen === 'library') return <Library library={library} nav={nav} onOpen={(entry) => setOpen({ entry })} />
  return (
    <main className="library">
      <header>{nav}</header>
      <h1 className="visually-hidden">{screen === 'evolution' ? 'Evolución' : 'Ajustes'}</h1>
      {library.errors.length > 0 && (
        <div className="notice error" role="alert">
          <ul>{library.errors.map((error, i) => <li key={i}>{error}</li>)}</ul>
          <button onClick={library.dismissErrors}>Cerrar aviso</button>
        </div>
      )}
      {screen === 'evolution'
        ? <Evolution library={library} onOpen={(entry, match) => setOpen({ entry, match })} onSettings={() => setScreen('settings')} />
        : <Settings entries={library.entries ?? []} />}
    </main>
  )
}
