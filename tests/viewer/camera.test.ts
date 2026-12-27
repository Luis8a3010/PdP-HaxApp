import { expect, it } from 'vitest'
import { fitCamera } from '../../src/renderer/viewer/camera'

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
