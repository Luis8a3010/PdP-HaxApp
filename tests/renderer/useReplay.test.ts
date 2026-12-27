// @vitest-environment jsdom
import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { ReplayData } from '../../src/core/replay/types'
import { useReplay } from '../../src/renderer/useReplay'

// jsdom no tiene Worker: se sustituye solo esa frontera.
class FakeWorker {
  static all: FakeWorker[] = []
  onmessage: ((event: { data: unknown }) => void) | null = null
  onerror: ((event: { preventDefault(): void }) => void) | null = null
  terminated = false
  constructor() { FakeWorker.all.push(this) }
  postMessage() { /* las respuestas las da la prueba */ }
  terminate() { this.terminated = true }
  reply(data: unknown) { act(() => this.onmessage?.({ data })) }
}

const dataOf = (frameCount: number) => ({ frameCount, matches: [] }) as unknown as ReplayData
const worker = async (index: number) => {
  await waitFor(() => expect(FakeWorker.all.length).toBeGreaterThan(index))
  return FakeWorker.all[index]!
}

beforeEach(() => {
  FakeWorker.all = []
  vi.stubGlobal('Worker', FakeWorker)
  window.api = {
    read: async () => new Uint8Array([1]),
    list: async () => [], add: vi.fn(), saveSummary: async () => undefined
  }
})
afterEach(() => { cleanup(); vi.unstubAllGlobals() })

it('informa del progreso y entrega los datos', async () => {
  const { result } = renderHook(() => useReplay('a'))
  expect(result.current.status).toBe('loading')
  const w = await worker(0)
  w.reply({ type: 'progress', ratio: 0.4 })
  expect(result.current).toMatchObject({ status: 'loading', progress: 0.4 })
  w.reply({ type: 'done', data: dataOf(7) })
  await waitFor(() => expect(result.current).toMatchObject({ status: 'ready', data: { frameCount: 7 } }))
})

it('al cambiar de replay cancela el anterior e ignora su respuesta', async () => {
  const { result, rerender } = renderHook(({ id }) => useReplay(id), { initialProps: { id: 'a' } })
  const first = await worker(0)
  rerender({ id: 'b' })
  expect(first.terminated).toBe(true)
  const second = await worker(1)
  first.reply({ type: 'done', data: dataOf(1) })
  second.reply({ type: 'done', data: dataOf(2) })
  await waitFor(() => expect(result.current.status).toBe('ready'))
  expect(result.current.data?.frameCount).toBe(2)
})

it('al salir detiene el análisis', async () => {
  const { unmount } = renderHook(() => useReplay('a'))
  const w = await worker(0)
  unmount()
  expect(w.terminated).toBe(true)
})

it('muestra el error del análisis', async () => {
  const { result } = renderHook(() => useReplay('a'))
  const w = await worker(0)
  w.reply({ type: 'error', message: 'No es un replay válido' })
  await waitFor(() => expect(result.current).toMatchObject({ status: 'error', error: 'No es un replay válido' }))
})

it('explica en español que falta el archivo guardado', async () => {
  window.api.read = async () => { throw new Error("Error invoking remote method 'library:read': ENOENT C:\\x") }
  const { result } = renderHook(() => useReplay('a'))
  await waitFor(() => expect(result.current.status).toBe('error'))
  expect(result.current.error).toBe('No se encontró el archivo guardado. Vuelve a importarlo.')
})
