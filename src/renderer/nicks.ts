const KEY = 'nicks'
const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()

function read(): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]')
    return Array.isArray(value) ? value.filter((nick) => typeof nick === 'string') : []
  } catch {
    return []
  }
}

export function forgetNick(nick: string): void {
  localStorage.setItem(KEY, JSON.stringify(read().filter((n) => !same(n, nick))))
}

export function rememberNick(nick: string): void {
  forgetNick(nick)
  localStorage.setItem(KEY, JSON.stringify([...read(), nick.trim()]))
}

/** Posición del usuario en la lista, o `null` si no aparece o hay varios candidatos. */
export function findMe(players: { name: string; minutes: number }[]): number | null {
  const nicks = read()
  const found = players.flatMap((p, i) => (p.minutes > 0 && nicks.some((nick) => same(nick, p.name)) ? [i] : []))
  return found.length === 1 ? found[0]! : null
}
