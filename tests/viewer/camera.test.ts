import { expect, it } from 'vitest'
import { fitCamera, followCamera } from '../../src/renderer/viewer/camera'

const stadium = { width: 1300, height: 670 }

it.each([[800, 600], [1920, 1080], [400, 900]])('encaja el estadio completo en %sx%s', (width, height) => {
  const { scale, x, y } = fitCamera(stadium, width, height)
  expect(x - stadium.width * scale).toBeGreaterThanOrEqual(-0.001)
  expect(x + stadium.width * scale).toBeLessThanOrEqual(width + 0.001)
  expect(y - stadium.height * scale).toBeGreaterThanOrEqual(-0.001)
  expect(y + stadium.height * scale).toBeLessThanOrEqual(height + 0.001)
  const fills = Math.max((stadium.width * 2 * scale) / width, (stadium.height * 2 * scale) / height)
  expect(fills).toBeCloseTo(1)
})

it('no falla si la ventana no tiene tamaño', () => {
  expect(Number.isFinite(fitCamera(stadium, 0, 0).scale)).toBe(true)
})

it('sigue al balón de cerca y lo deja en el centro', () => {
  const { scale, x, y } = followCamera(stadium, { x: 200, y: 100 }, 800, 600)
  expect(scale).toBeGreaterThan(fitCamera(stadium, 800, 600).scale)
  expect(x + 200 * scale).toBeCloseTo(400)
  expect(y + 100 * scale).toBeCloseTo(300)
})

it('no enseña más allá del borde del estadio', () => {
  const { scale, x, y } = followCamera(stadium, { x: -1290, y: 660 }, 800, 600)
  expect(x - stadium.width * scale).toBeCloseTo(0)
  expect(y + stadium.height * scale).toBeCloseTo(600)
})

it('en un mapa pequeño muestra el estadio entero', () => {
  const small = { width: 300, height: 150 }
  expect(followCamera(small, { x: 50, y: 0 }, 800, 600)).toEqual(fitCamera(small, 800, 600))
})
