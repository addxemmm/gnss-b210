import { json } from './client'

export type BenchCheck = {
  id: string
  ok: boolean | null
  detail: string
  advice: string | null
  local_only: boolean
}

export type BenchPreflight = {
  schema: number
  generated_utc: string
  ok: boolean
  blocking: string[]
  checks: BenchCheck[]
}

export async function getBenchPreflight(): Promise<BenchPreflight> {
  return json(await fetch('/api/v1/bench/preflight', { cache: 'no-store' }))
}

/**
 * Skyplot payload.  The backend may describe a satellite with either
 * `az_deg`/`el_deg` or `az`/`el`; normalize once in `SkyplotCard`.
 */
export type SkyplotSatellite = {
  prn?: string | number
  system?: string
  constellation?: string
  signal?: string
  az_deg?: number
  el_deg?: number
  az?: number
  el?: number
  cn0?: number
  cn0_dbhz?: number
  doppler_hz?: number
  doppler?: number
  pilot?: boolean
  is_pilot?: boolean
}

export type SkyplotAtmosphere = {
  iono_model?: string | null
  tropo_model?: string | null
  [key: string]: unknown
}

export type SkyplotResponse = {
  schema?: number
  available?: boolean
  source?: 'live' | 'job' | 'latest' | 'none' | string
  generated_utc?: string
  kind?: 'run' | 'job'
  id?: string
  signal?: string | null
  rf_freq_hz?: number | null
  sample_rate_hz?: number | null
  atmosphere?: SkyplotAtmosphere | null
  satellites: SkyplotSatellite[]
  message?: string | null
}

export async function getBenchSkyplot(params?: {
  kind?: 'run' | 'job'
  id?: string
}): Promise<SkyplotResponse> {
  const qs = new URLSearchParams()
  if (params?.kind) qs.set('kind', params.kind)
  if (params?.id) qs.set('id', params.id)
  const query = qs.toString()
  return json(
    await fetch(`/api/v1/bench/skyplot${query ? `?${query}` : ''}`, { cache: 'no-store' }),
  )
}

export type TruthPoint = {
  utc: string | null
  lat: number
  lon: number
  alt: number
  ve: number
  vn: number
  vu: number
}

export type TruthSample = {
  kind: 'run' | 'job'
  id: string
  points: TruthPoint[]
  total_rows: number
  sampled: number
  sha256_16: string
}

export type DualRxPoint = { lat: number; lon: number; alt?: number }

/**
 * Per-receiver summary from `python/dual_rx_report.py`.  The writer emits
 * `p95_horizontal_m` / `cn0_max_dbhz` / `used_svs`; older artifacts may only
 * carry shorter aliases, so readers pick the first present key.
 */
export type DualRxReceiverSummary = {
  p95_horizontal_m?: number | null
  p95_3d_m?: number | null
  cn0_max_dbhz?: number | null
  cn0_avg_dbhz?: number | null
  used_svs?: number | null
  visible_svs?: number | null
  [key: string]: unknown
}

export type DualRxSummary = {
  ub482?: DualRxReceiverSummary | null
  phone?: DualRxReceiverSummary | null
  underflows?: number | null
  source_stalls?: number | null
}

export type DualRxTracks = {
  truth?: DualRxPoint[]
  ub482?: DualRxPoint[]
  phone?: DualRxPoint[]
}

export type DualRxResponse = {
  available: boolean
  generated_utc: string | null
  run_id: string | null
  summary: DualRxSummary | null
  tracks: DualRxTracks | null
}

export const EMPTY_DUAL_RX: DualRxResponse = {
  available: false,
  generated_utc: null,
  run_id: null,
  summary: null,
  tracks: null,
}

/**
 * Latest dual-receiver comparison.  A missing artifact (or an older backend
 * without the route) is a normal empty state, never a page error.
 */
export async function getBenchDualRx(): Promise<DualRxResponse> {
  try {
    return await json<DualRxResponse>(
      await fetch('/api/v1/bench/dual-rx', { cache: 'no-store' }),
    )
  } catch {
    return EMPTY_DUAL_RX
  }
}

export async function getTruthSample(
  kind: 'run' | 'job',
  id: string,
  points = 200,
): Promise<TruthSample> {
  return json(
    await fetch(`/api/v1/bench/truth/${kind}/${encodeURIComponent(id)}?points=${points}`, {
      cache: 'no-store',
    }),
  )
}
