import { sameNick } from '../core/evolution/compute'

const KEY = 'nicks'

export function listNicks(): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]')
    return Array.isArray(value) ? value.filter((nick) => typeof nick === 'string') : []
  } catch {
    return []
  }
}

export function forgetNick(nick: string): void {
  localStorage.setItem(KEY, JSON.stringify(listNicks().filter((n) => !sameNick(n, nick))))
}

export function rememberNick(nick: string): void {
  if (nick.trim() === '') return
  forgetNick(nick)
  localStorage.setItem(KEY, JSON.stringify([...listNicks(), nick.trim()]))
}

/** Posición del usuario en la lista, o `null` si no aparece o hay varios candidatos. */
export function findMe(players: { name: string; minutes: number }[]): number | null {
  const nicks = listNicks()
  const found = players.flatMap((p, i) => (p.minutes > 0 && nicks.some((nick) => sameNick(nick, p.name)) ? [i] : []))
  return found.length === 1 ? found[0]! : null
}

/** Nicks de la biblioteca que contienen uno del usuario, como "Luih Banned" para "Luih". */
export function suggestNicks(names: string[], nicks: string[]): string[] {
  const found = names.map((name) => name.trim()).filter((name) =>
    !nicks.some((nick) => sameNick(nick, name)) &&
    nicks.some((nick) => nick.length >= 3 && name.toLowerCase().includes(nick.toLowerCase())))
  return [...new Set(found)].sort((a, b) => a.localeCompare(b, 'es'))
}
