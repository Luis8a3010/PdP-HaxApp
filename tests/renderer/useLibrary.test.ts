// @vitest-environment jsdom
import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useLibrary } from '../../src/renderer/useLibrary'
import { SUMMARY_VERSION, type ReplayEntry, type ReplaySummary } from '../../src/shared/library'

const current: ReplaySummary = { version: SUMMARY_VERSION, stadium: 'RS', matches: [] }
const entry = (id: string, summary: ReplaySummary | null): ReplayEntry =>
  ({ id, name: id, addedAt: '', recordedAt: '2026-01-01', summary })

let stored: ReplayEntry[]
let analyzed: number
class FakeWorker {
  onmessage: ((event: { data: unknown }) => void) | null = null
  terminate() { /* nada que parar */ }
  postMessage({ bytes }: { bytes: Uint8Array }) {
    analyzed++
    const data = bytes[0] === 0 ? { type: 'error', message: 'dañado' } : { type: 'done', summary: current }
    setTimeout(() => act(() => this.onmessage?.({ data })))
  }
}

beforeEach(() => {
  analyzed = 0
  vi.stubGlobal('Worker', FakeWorker)
  window.api = {
    add: vi.fn(),
    list: async () => [...stored],
    read: async (id) => new Uint8Array([id === 'roto' ? 0 : 1]),
    saveSummary: async (id, summary) => { stored = stored.map((e) => (e.id === id ? { ...e, summary } : e)) }
  }
})
afterEach(() => { cleanup(); vi.unstubAllGlobals() })

it('recalcula solo los resúmenes de otra versión', async () => {
  stored = [entry('viejo', { stadium: 'RS', matches: [] } as never), entry('nuevo', current), entry('vacio', null)]
  const { result } = renderHook(() => useLibrary())
  await waitFor(() => expect(result.current.entries).toHaveLength(3))
  act(() => result.current.updateSummaries())
  expect(result.current.updating).toEqual({ done: 0, total: 2 })
  await waitFor(() => expect(result.current.updating).toBeNull())
  expect(analyzed).toBe(2)
  expect(result.current.entries!.every((e) => e.summary?.version === SUMMARY_VERSION)).toBe(true)
})

it('avisa del que falla, sigue con los demás y no lo repite sin parar', async () => {
  stored = [entry('roto', null), entry('vacio', null)]
  const { result } = renderHook(() => useLibrary())
  await waitFor(() => expect(result.current.entries).toHaveLength(2))
  act(() => result.current.updateSummaries())
  await waitFor(() => expect(result.current.updating).toBeNull())
  expect(result.current.errors).toEqual(['No se pudo actualizar roto: dañado'])
  expect(stored.find((e) => e.id === 'vacio')!.summary).toEqual(current)
  act(() => result.current.updateSummaries())
  expect(result.current.updating).toBeNull()
  expect(analyzed).toBe(2)
})
