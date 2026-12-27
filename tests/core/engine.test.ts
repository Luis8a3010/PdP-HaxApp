import pako from 'pako'
import { expect, it } from 'vitest'
import { openReplay, ReplayError } from '../../src/core/replay/engine'
import { realReplay } from '../helpers/replays'

const real = realReplay('HBReplay-2024-05-02-20h25m.hbr2')

it('rechaza un archivo que no es un replay', () => {
  expect(() => openReplay(new Uint8Array([1, 2, 3]), {})).toThrow(ReplayError)
})

it('rechaza un archivo vacío', () => {
  expect(() => openReplay(new Uint8Array(), {})).toThrow(ReplayError)
})

it.skipIf(!real)('distingue un replay de otra versión', () => {
  const other = real!.slice()
  other[7] = 2
  expect(() => openReplay(other, {})).toThrow(expect.objectContaining({ code: 'version' }))
})

it.skipIf(!real)('rechaza un replay cortado a la mitad', () => {
  expect(() => openReplay(real!.slice(0, real!.length / 2), {})).toThrow(ReplayError)
})

it.skipIf(!real)('llega al final sin esperar en tiempo real', () => {
  let ticks = 0
  const engine = openReplay(real!, { onGameTick: () => { ticks++ } })
  while (engine.advance(100)) { /* sigue hasta el final */ }
  engine.destroy()
  expect(ticks).toBe(12732)
})

it('rechaza un archivo pequeño que se expande sin límite', () => {
  const zeros = pako.deflateRaw(new Uint8Array(150 * 1024 * 1024), { level: 1 })
  const bomb = new Uint8Array(12 + zeros.length)
  bomb.set([0x48, 0x42, 0x52, 0x32, 0, 0, 0, 3, 0, 0, 1, 0])
  bomb.set(zeros, 12)
  expect(() => openReplay(bomb, {})).toThrow(expect.objectContaining({ code: 'tooLong' }))
})
