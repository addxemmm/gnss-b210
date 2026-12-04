import { afterEach, describe, expect, it, vi } from 'vitest'
import { getBenchDualRx } from '../api'

const payload = {
  available: true,
  generated_utc: '2026-12-04T08:00:00Z',
  run_id: 'run-42',
  summary: {
    ub482: { p95_horizontal_m: 1.85, cn0_max_dbhz: 45.5, used_svs: 21 },
    phone: { cn0_max_dbhz: 42.9, used_svs: 13 },
    underflows: 2,
    source_stalls: 1,
  },
  tracks: {
    truth: [
      { lat: 39.9, lon: 116.4, alt: 50 },
      { lat: 39.901, lon: 116.401, alt: 50 },
    ],
    ub482: [
      { lat: 39.9, lon: 116.4 },
      { lat: 39.901, lon: 116.401 },
    ],
    phone: [
      { lat: 39.9, lon: 116.4 },
      { lat: 39.9005, lon: 116.4005 },
    ],
  },
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('getBenchDualRx', () => {
  it('returns the empty state for a 404 instead of throwing', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response('not found', { status: 404 })))
    await expect(getBenchDualRx()).resolves.toEqual({
      available: false,
      generated_utc: null,
      run_id: null,
      summary: null,
      tracks: null,
    })
  })

  it('returns the empty state when the network fails', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => Promise.reject(new Error('offline'))))
    await expect(getBenchDualRx()).resolves.toMatchObject({ available: false, tracks: null })
  })

  it('passes an available artifact through unchanged', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify(payload), { status: 200 })),
    )
    await expect(getBenchDualRx()).resolves.toEqual(payload)
  })
})
