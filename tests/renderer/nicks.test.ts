// @vitest-environment jsdom
import { beforeEach, expect, it } from 'vitest'
import { findMe, forgetNick, listNicks, rememberNick, suggestNicks } from '../../src/renderer/nicks'

const players = (...names: string[]) => names.map((name) => ({ name, minutes: 5 }))
beforeEach(() => localStorage.clear())

it('no elige a nadie si no conoce ningún nick', () => {
  expect(findMe(players('Luih', 'ana'))).toBeNull()
})

it('reconoce un nick recordado sin importar mayúsculas ni espacios', () => {
  rememberNick('Luih ')
  expect(findMe(players('ana', 'luih'))).toBe(1)
})

it('recuerda varios nicks', () => {
  rememberNick('Luih')
  rememberNick('Luih Banned')
  expect(findMe(players('Luih Banned', 'ana'))).toBe(0)
})

it('no elige si hay varios candidatos', () => {
  rememberNick('Luih')
  expect(findMe(players('Luih', 'Luih'))).toBeNull()
})

it('no cuenta como candidato a quien no llegó a jugar', () => {
  rememberNick('Luih')
  expect(findMe([{ name: 'Luih', minutes: 0 }, { name: 'Luih', minutes: 5 }])).toBe(1)
})

it('olvida un nick', () => {
  rememberNick('Luih')
  forgetNick('luih')
  expect(findMe(players('Luih'))).toBeNull()
})

it('ignora datos guardados dañados', () => {
  localStorage.setItem('nicks', '{"a":')
  expect(findMe(players('Luih'))).toBeNull()
  localStorage.setItem('nicks', '[1, null]')
  expect(findMe(players('Luih'))).toBeNull()
})

it('sugiere los nicks de la biblioteca que contienen uno mío', () => {
  rememberNick('Luih')
  expect(suggestNicks(['ana', 'Luih Banned', 'FÜHRER LUIH', 'luih', 'Luih Banned'], listNicks())).toEqual(['FÜHRER LUIH', 'Luih Banned'])
})

it('un nick de una o dos letras no sugiere nada', () => {
  expect(suggestNicks(['ana', 'juan'], ['a', 'an'])).toEqual([])
})
