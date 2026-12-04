import { describe, expect, it } from 'vitest'
import { buildQuickPayload, type QuickPayloadInput } from '../quickPayload'

const base: QuickPayloadInput = {
  mode: 'route',
  signal: 'GPS L1 C/A',
  txChannel: 0,
  qzssIgnoreHealth: false,
  outages: [],
  lat: -1.2864,
  lon: 36.8172,
  alt: 1795,
  preset: 'car_city',
  motionSpeed: 12,
  motionAccel: null,
  motionDecel: null,
  stopAtEnd: null,
  durationS: 300,
  fs: 2_500_000,
  cn0: 45,
  maxSat: 12,
  galMaxSat: 8,
  bdsMaxSat: 10,
  routeHold: 120,
  climbM: 200,
  gain: 85,
  atten: 0,
  tx: true,
  loop: true,
  geometry: {
    type: 'LineString',
    coordinates: [
      [36.8172, -1.2864],
      [36.826, -1.3006],
    ],
  },
  segments: [],
}

describe('buildQuickPayload', () => {
  it('passes climb_m through for route sessions', () => {
    const payload = buildQuickPayload(base)
    expect(payload.climb_m).toBe(200)
    expect(payload.mode).toBe('route')
    expect(payload.geometry?.coordinates).toHaveLength(2)
    expect(payload.route_hold_s).toBe(120)
    expect(payload.loop).toBe(true)
  })

  it('drops climb_m and geometry for static sessions', () => {
    const payload = buildQuickPayload({
      ...base,
      mode: 'static',
      geometry: null,
    })
    expect(payload.climb_m).toBeUndefined()
    expect(payload.geometry).toBeNull()
    expect(payload.segments).toBeUndefined()
  })

  it('only sends the QZSS health override for QZSS-capable signals', () => {
    expect(buildQuickPayload({ ...base, qzssIgnoreHealth: true }).qzss_ignore_health).toBeUndefined()
    expect(
      buildQuickPayload({
        ...base,
        signal: 'Multi L1 (GPS+GAL+QZSS)',
        qzssIgnoreHealth: true,
      }).qzss_ignore_health,
    ).toBe(true)
  })

  it('omits empty outage windows and includes non-empty ones', () => {
    expect(buildQuickPayload(base).outage_windows).toBeUndefined()
    const withOutage = buildQuickPayload({
      ...base,
      outages: [{ start_s: 210, end_s: 230 }],
    })
    expect(withOutage.outage_windows).toEqual([{ start_s: 210, end_s: 230 }])
  })

  it('omits atmospheric models when switched off', () => {
    const payload = buildQuickPayload({ ...base, ionoModel: 'off', tropoModel: 'off' })
    expect(payload.iono_model).toBeUndefined()
    expect(payload.tropo_model).toBeUndefined()
    expect('iono_model' in payload).toBe(true)
    expect(payload.iono_model).not.toBe('off')
  })

  it('forwards Klobuchar ionosphere and Saastamoinen troposphere', () => {
    const payload = buildQuickPayload({
      ...base,
      ionoModel: 'klobuchar',
      tropoModel: 'saastamoinen',
    })
    expect(payload.iono_model).toBe('klobuchar')
    expect(payload.tropo_model).toBe('saastamoinen')

    const ionoOnly = buildQuickPayload({ ...base, ionoModel: 'klobuchar' })
    expect(ionoOnly.iono_model).toBe('klobuchar')
    expect(ionoOnly.tropo_model).toBeUndefined()
  })

  it('omits M15-2 impairments entirely when off or empty', () => {
    const payload = buildQuickPayload({
      ...base,
      elevCn0Model: 'off',
      maskSectors: [],
      multipath: '   ',
      jammers: [],
    })
    expect(payload.elev_cn0_model).toBeUndefined()
    expect(payload.mask_sectors).toBeUndefined()
    expect(payload.multipath).toBeUndefined()
    expect(payload.jammers).toBeUndefined()
    const wire = JSON.parse(JSON.stringify(payload)) as Record<string, unknown>
    expect(wire).not.toHaveProperty('elev_cn0_model')
    expect(wire).not.toHaveProperty('mask_sectors')
    expect(wire).not.toHaveProperty('multipath')
    expect(wire).not.toHaveProperty('jammers')
  })

  it('forwards active M15-2 impairments with multipath trimmed', () => {
    const payload = buildQuickPayload({
      ...base,
      elevCn0Model: 'hemisphere',
      maskSectors: ['330:30:40', '90:120:15'],
      multipath: ' 0.5:6:0.2 ',
      jammers: ['band:0:18:45:65'],
    })
    expect(payload.elev_cn0_model).toBe('hemisphere')
    expect(payload.mask_sectors).toEqual(['330:30:40', '90:120:15'])
    expect(payload.multipath).toBe('0.5:6:0.2')
    expect(payload.jammers).toEqual(['band:0:18:45:65'])
  })
})
