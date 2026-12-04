import type { ElevCn0Model, OutageWindow, QuickStartPayload } from './api'

export type PayloadSegment = {
  geometry: { type: 'LineString'; coordinates: [number, number][] }
  speed_mps?: number
  accel_mps2?: number
  decel_mps2?: number
  stop_s?: number
}

export type QuickPayloadInput = {
  mode: 'static' | 'route'
  signal: string
  txChannel: 0 | 1
  qzssIgnoreHealth: boolean
  outages: OutageWindow[]
  lat: number
  lon: number
  alt: number
  preset: string
  motionSpeed: number | null
  motionAccel: number | null
  motionDecel: number | null
  stopAtEnd: number | null
  durationS: number
  fs: number
  cn0: number
  maxSat: number
  galMaxSat: number
  bdsMaxSat: number
  routeHold: number
  climbM: number | null
  start?: string
  gain: number
  atten: number
  ionoModel?: 'off' | 'klobuchar'
  tropoModel?: 'off' | 'saastamoinen'
  elevCn0Model?: ElevCn0Model
  maskSectors?: string[]
  multipath?: string | null
  jammers?: string[]
  tx: boolean
  loop: boolean
  geometry: { type: 'LineString'; coordinates: [number, number][] } | null
  segments: PayloadSegment[]
}

/**
 * Build the /api/v1/quick/start payload.  Kept as a pure function so the
 * console page stays thin and the flag rules (QZSS / climb / loop) are tested.
 */
export function buildQuickPayload(input: QuickPayloadInput): QuickStartPayload {
  const route = input.mode === 'route'
  return {
    mode: input.mode,
    signal: input.signal,
    tx_channel: input.txChannel,
    qzss_ignore_health: input.signal.includes('QZSS') ? input.qzssIgnoreHealth : undefined,
    outage_windows: input.outages.length ? input.outages : undefined,
    lat: input.lat,
    lon: input.lon,
    alt: input.alt,
    preset: input.preset,
    motion_speed_mps: input.motionSpeed ?? undefined,
    motion_accel_mps2: input.motionAccel ?? undefined,
    motion_decel_mps2: input.motionDecel ?? undefined,
    stop_at_end_s: input.stopAtEnd ?? undefined,
    duration_s: input.durationS,
    fs: input.fs,
    cn0: input.cn0,
    max_sat: input.maxSat,
    gal_max_sat: input.galMaxSat,
    bds_max_sat: input.bdsMaxSat,
    route_hold_s: input.routeHold,
    climb_m: route && input.climbM != null ? input.climbM : undefined,
    start: input.start || undefined,
    gain: input.gain,
    atten_db: input.atten,
    iono_model:
      input.ionoModel && input.ionoModel !== 'off' ? input.ionoModel : undefined,
    tropo_model:
      input.tropoModel && input.tropoModel !== 'off' ? input.tropoModel : undefined,
    elev_cn0_model:
      input.elevCn0Model && input.elevCn0Model !== 'off' ? input.elevCn0Model : undefined,
    mask_sectors: input.maskSectors?.length ? input.maskSectors : undefined,
    multipath: input.multipath?.trim() ? input.multipath.trim() : undefined,
    jammers: input.jammers?.length ? input.jammers : undefined,
    tx: input.tx,
    loop: input.loop,
    geometry: route ? input.geometry : null,
    segments: route ? input.segments : undefined,
  }
}
