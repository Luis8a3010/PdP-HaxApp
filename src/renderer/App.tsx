import { useState } from 'react'
import type { ReplayEntry } from '../shared/library'
import { Library } from './screens/Library'
import { MatchScreen } from './screens/Match'
import { useLibrary } from './useLibrary'

export function App() {
  const library = useLibrary()
  const [open, setOpen] = useState<ReplayEntry | null>(null)

  if (open) {
    return <MatchScreen entry={open} onBack={() => { setOpen(null); void library.refresh() }} />
  }
  return <Library library={library} onOpen={setOpen} />
}
