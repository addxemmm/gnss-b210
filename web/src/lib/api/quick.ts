import { json } from './client'
import type { EphemerisMeta } from './ephemeris'

export type SignalProfile = {
  fs: number
  cn0: number
  gain: number
  atten_db: number
  duration_s: number
  loop: boolean
  route_hold_s: number
  max_sat: number
  gal_max_sat: number
  bds_max_sat: number
  mcr_hz: number
  modulation: string
  note: string
}

export type QuickDefaults = {
  ephemeris_id: string | null
  signal: string
  duration_s: number
  fs: number
  freq: number
  cn0: number
  elev_mask: number
  max_sat: number
  gal_max_sat?: number
  bds_max_sat?: number
  route_hold_s?: number
  gain: number
  atten_db: number
  start_mode: 'now' | 'ephemeris' | 'custom'
  start: string
  loop: boolean
  tx_after_generate: boolean
}

export type QuickDefaultsResolved = {
  defaults: QuickDefaults
  ephemeris: EphemerisMeta | null
  start: string
  signal_profiles?: Record<string, SignalProfile>
  available_ephemeris: EphemerisMeta[]
}

export type QuickSession = {
  id: string
  state:
    | 'queued'
    | 'generating'
    | 'starting_tx'
    | 'transmitting'
    | 'ready'
    | 'done'
    | 'failed'
    | 'stopped'
  mode: 'static' | 'route'
  signal?: string
  tx_channel?: number
  preset?: string | null
  lat: number
  lon: number
  alt: number
  created_at: string
  updated_at: string
  progress: number
  message: string
  live?: boolean
  chunks_generated?: number
  generated_started_at?: string
  generated_ended_at?: string
  job_id?: string | null
  job_state?: string
  artifacts?: string[]
  tx_running?: boolean
  tx_exit_code?: number | null
  tx_started_at?: string
  tx_sent_s?: number
  tx_duration_s?: number
  stream_storage?: 'shm' | 'disk'
  cn0?: number
  gain?: number
  atten_db?: number
  ephemeris_id?: string
  sim_start?: string
  age_s?: number
  underflows?: number
  source_stalls?: number
  gain_online?: number
  tx_rate_msps?: number
  iono_model?: IonoModel
  tropo_model?: TropoModel
  error?: string | null
  job_error?: string | null
}

export type QuickStatus = {
  session: QuickSession | null
  device: {
    found: boolean
    serial: string
    uhd: string
    usb: string
    fpga_ok: boolean
    gpsdo: boolean
  }
  tx_allowed: boolean
  warnings: string[]
  disk_free_gb?: number
  shm_free_gb?: number
  defaults: QuickDefaultsResolved
}

export type OutageWindow = {
  start_s: number
  end_s: number
}

/** M15-1 atmospheric propagation models (omit/off = none). */
export type IonoModel = 'off' | 'klobuchar'
export type TropoModel = 'off' | 'saastamoinen'

/** M15-2 physical-layer impairments (omit/off = none). */
export type ElevCn0Model = 'off' | 'hemisphere'

export type QuickStartPayload = {
  mode: 'static' | 'route'
  signal?: string
  tx_channel?: 0 | 1
  qzss_ignore_health?: boolean
  force?: boolean
  outage_windows?: OutageWindow[]
  lat: number
  lon: number
  alt: number
  geometry?: { type: 'LineString'; coordinates: [number, number][] } | null
  segments?: Array<{
    geometry: { type: 'LineString'; coordinates: [number, number][] }
    speed_mps?: number
    accel_mps2?: number
    decel_mps2?: number
    stop_s?: number
  }>
  preset?: string
  motion_speed_mps?: number
  motion_accel_mps2?: number
  motion_decel_mps2?: number
  stop_at_end_s?: number
  duration_s?: number
  fs?: number
  cn0?: number
  max_sat?: number
  gal_max_sat?: number
  bds_max_sat?: number
  route_hold_s?: number
  climb_m?: number
  gain?: number
  atten_db?: number
  iono_model?: IonoModel
  tropo_model?: TropoModel
  /** M15-2 impairments; omitted when off so legacy payloads stay identical. */
  elev_cn0_model?: ElevCn0Model
  mask_sectors?: string[]
  multipath?: string
  jammers?: string[]
  tx?: boolean
  loop?: boolean
  start?: string | null
  name?: string
}

export async function getQuickStatus(): Promise<QuickStatus> {
  return json(await fetch('/api/v1/quick/status', { cache: 'no-store' }))
}

export async function getQuickDefaults(): Promise<QuickDefaultsResolved> {
  return json(await fetch('/api/v1/quick/defaults', { cache: 'no-store' }))
}

export async function startQuickSim(payload: QuickStartPayload): Promise<QuickSession> {
  return json(
    await fetch('/api/v1/quick/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    }),
  )
}

export async function stopQuickSim(
  sessionId?: string | null,
): Promise<{ stopped: boolean; session?: QuickSession }> {
  const query = sessionId ? `?session_id=${encodeURIComponent(sessionId)}` : ''
  return json(await fetch(`/api/v1/quick/stop${query}`, { method: 'POST' }))
}

export async function setQuickGain(
  gain: number,
  sessionId?: string | null,
): Promise<{ ok: boolean; session_id: string; gain: number }> {
  return json(
    await fetch('/api/v1/quick/gain', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ gain, session_id: sessionId ?? undefined }),
    }),
  )
}

export async function getQuickLog(lines = 80): Promise<string> {
  const r = await json<{ log: string }>(
    await fetch(`/api/v1/quick/log?lines=${lines}`, { cache: 'no-store' }),
  )
  return r.log
}

export async function saveQuickDefaults(
  patch: Partial<QuickDefaults>,
): Promise<QuickDefaultsResolved> {
  return json(
    await fetch('/api/v1/quick/defaults', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(patch),
    }),
  )
}
