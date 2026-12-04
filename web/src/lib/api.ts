export type GnssSignal = {
  system: string
  signal: string
  band: string
  freq_mhz: number
  modulation: string
  min_fs_msps: number
  status: 'implemented' | 'planned'
  note: string
}

export type GnssCapabilities = {
  systems: string[]
  implemented: string[]
  signals: GnssSignal[]
  note: string
}

export type SdrDriverSpec = {
  id: string
  name: string
  cli_driver: string
  status: 'active' | 'planned'
  freq_min_hz: number
  freq_max_hz: number
  max_bw_hz: number
  sample_rate_min_hz: number
  sample_rate_max_hz: number
  mcr_min_hz: number | null
  mcr_max_hz: number | null
  tx_channels: number
  shared_tx_lo: boolean
  gain_min_db: number
  gain_max_db: number
  requires_fpga_md5: boolean
  serial_whitelist: boolean
  supports_mcr: boolean
  notes: string
}

export type SdrDevice = {
  id: string
  type: string
  driver: string
  serial: string
  uhd_args: string
  found: boolean
  usb: string
  gpsdo: boolean
  fpga_ok: boolean
  capabilities: SdrDriverSpec
}

export type DevicesResponse = {
  devices: SdrDevice[]
  active_driver: string
  drivers: SdrDriverSpec[]
}

export async function getDevices(): Promise<DevicesResponse> {
  return json(await fetch('/api/v1/devices'))
}

export async function getGnssCapabilities(): Promise<GnssCapabilities> {
  return json(await fetch('/api/v1/gnss/capabilities'))
}

export type Health = {
  ok: boolean
  warnings?: string[]
  checks: Record<string, boolean>
  fpga: {
    path: string
    md5: string | null
    expected: string
    ok: boolean
    backup: string
    backup_md5: string | null
  }
  device: {
    found: boolean
    serial_expected: string
    uhd_find_devices_rc: number
    raw: string
  }
  uhd: string
  usb: string
  disk_free_gb: number
  clock: { gpsdo: boolean; source: string; note: string }
  tx_allowed: boolean
  version: string
}

export type EphemerisMeta = {
  id: string
  filename: string
  path: string
  sha256: string
  uploaded_at: string
  rinex_version: string
  records_approx: number
  size_bytes: number
  first_epoch?: string | null
  last_epoch?: string | null
}

export type Job = {
  id: string
  name: string
  state: 'queued' | 'running' | 'finished' | 'failed' | 'stopped'
  created_at: string
  started_at?: string | null
  ended_at?: string | null
  exit_code?: number | null
  error?: string | null
  params: Record<string, unknown>
  artifacts: string[]
  progress: number
  disk_bytes?: number
}

export class ApiError extends Error {
  status: number
  detail: unknown

  constructor(status: number, detail: unknown, text: string) {
    super(`HTTP ${status}: ${text}`)
    this.name = 'ApiError'
    this.status = status
    this.detail = detail
  }
}

async function json<T>(r: Response): Promise<T> {
  if (!r.ok) {
    const text = await r.text()
    let detail: unknown = text
    try {
      const parsed = JSON.parse(text) as { detail?: unknown }
      detail = parsed.detail ?? parsed
    } catch {
      // keep the raw text
    }
    throw new ApiError(r.status, detail, text)
  }
  return r.json() as Promise<T>
}

export async function getHealth(): Promise<Health> {
  return json(await fetch('/api/v1/health', { cache: 'no-store' }))
}

export async function getEphemeris(): Promise<EphemerisMeta[]> {
  const r = await json<{ items: EphemerisMeta[] }>(await fetch('/api/v1/ephemeris'))
  return r.items
}

export async function uploadEphemeris(file: File): Promise<EphemerisMeta> {
  const form = new FormData()
  form.append('file', file)
  return json(await fetch('/api/v1/ephemeris/upload', { method: 'POST', body: form }))
}

export async function fetchLatestEphemeris(): Promise<EphemerisMeta> {
  return json(await fetch('/api/v1/ephemeris/fetch-latest', { method: 'POST' }))
}

export async function deleteEphemeris(id: string): Promise<void> {
  await json(await fetch(`/api/v1/ephemeris/${id}`, { method: 'DELETE' }))
}

export async function getJobs(): Promise<Job[]> {
  const r = await json<{ items: Job[] }>(await fetch('/api/v1/jobs'))
  return r.items
}

export async function getJob(id: string): Promise<Job> {
  return json(await fetch(`/api/v1/jobs/${id}`))
}

export async function createJob(params: Record<string, unknown>): Promise<Job> {
  return json(
    await fetch('/api/v1/jobs', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(params),
    }),
  )
}

export async function startJob(id: string): Promise<Job> {
  return json(await fetch(`/api/v1/jobs/${id}/start`, { method: 'POST' }))
}

export async function stopJob(id: string): Promise<Job> {
  return json(await fetch(`/api/v1/jobs/${id}/stop`, { method: 'POST' }))
}

export async function getJobLogs(id: string, tail = 300): Promise<string> {
  const r = await json<{ log: string }>(await fetch(`/api/v1/jobs/${id}/logs?tail=${tail}`))
  return r.log
}

/** Fetch a text artifact (manifest.json / truth.csv) for inline preview. */
export async function getJobArtifact(id: string, name: string, maxBytes = 240_000): Promise<string> {
  const res = await fetch(`/api/v1/jobs/${id}/artifacts/${encodeURIComponent(name)}`, {
    cache: 'no-store',
  })
  if (!res.ok) throw new Error(`读取 ${name} 失败：HTTP ${res.status}`)
  const text = await res.text()
  return text.length > maxBytes ? text.slice(0, maxBytes) : text
}

export async function deleteJob(id: string): Promise<{ id: string; freed_bytes: number }> {
  return json(await fetch(`/api/v1/jobs/${id}`, { method: 'DELETE' }))
}

export async function renameJob(id: string, name: string): Promise<Job> {
  return json(
    await fetch(`/api/v1/jobs/${id}`, {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ name }),
    }),
  )
}

export async function editJob(
  id: string,
  patch: { name?: string; params?: Record<string, unknown> },
): Promise<Job> {
  return json(
    await fetch(`/api/v1/jobs/${id}`, {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(patch),
    }),
  )
}

export type BulkDeleteResult = {
  deleted: number
  ids: string[]
  freed_bytes: number
  failures: Array<{ id: string; error: string }>
}

export async function bulkDeleteJobs(body: {
  ids?: string[]
  states?: string[]
  keep_latest?: number
  older_than_hours?: number
}): Promise<BulkDeleteResult> {
  return json(
    await fetch('/api/v1/jobs/bulk-delete', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    }),
  )
}

export async function updateSignalProfile(
  signal: string,
  patch: Partial<SignalProfile>,
): Promise<SignalProfile> {
  return json(
    await fetch(`/api/v1/gnss/profiles/${encodeURIComponent(signal)}`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(patch),
    }),
  )
}

export async function resetSignalProfile(signal: string): Promise<SignalProfile> {
  return json(
    await fetch(`/api/v1/gnss/profiles/${encodeURIComponent(signal)}`, { method: 'DELETE' }),
  )
}

export type RouteItem = {
  id: string
  name?: string
  geometry: { type: 'LineString'; coordinates: [number, number][] }
  distance_m: number
  duration_s: number
  waypoints?: { lat: number; lon: number }[]
  segments?: Array<{
    geometry: { type: 'LineString'; coordinates: [number, number][] }
    distance_m?: number
    duration_s?: number
    speed_mps?: number
    stop_s?: number
  }>
}

export async function getRoutes(): Promise<RouteItem[]> {
  const r = await json<{ routes: RouteItem[] }>(await fetch('/api/v1/routes'))
  return r.routes
}

export type MotionPreset = {
  id: string
  name: string
  target_speed_mps: number
  accel_mps2: number
  decel_mps2: number
  max_lat_accel: number
  max_yaw_rate_dps: number
}

export async function getMotionPresets(): Promise<MotionPreset[]> {
  const r = await json<{ presets: MotionPreset[] }>(await fetch('/api/v1/motion/presets'))
  return r.presets
}

export type TrajectoryRequest = {
  geometry: { type: 'LineString'; coordinates: [number, number][] }
  segments?: Array<{
    geometry: { type: 'LineString'; coordinates: [number, number][] }
    speed_mps?: number
    accel_mps2?: number
    decel_mps2?: number
    stop_s?: number
  }>
  profile: Record<string, unknown>
  altitude_m?: number
  climb_m?: number
  rate_hz?: number
}

export type TrajectoryResponse = {
  points: Array<{
    t: number
    lat: number
    lon: number
    alt: number
    speed_mps: number
    heading_deg: number
    phase: string
  }>
  distance_m: number
  duration_s: number
  warnings?: string[]
}

export type TrajectoryMeta = {
  id: string
  path: string
  points: number
  distance_m: number
  duration_s: number
  warnings?: string[]
  created_at: string
}

export async function saveTrajectory(req: TrajectoryRequest): Promise<TrajectoryMeta> {
  return json(
    await fetch('/api/v1/trajectories', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
    }),
  )
}

export async function getTrajectories(): Promise<TrajectoryMeta[]> {
  const r = await json<{ items: TrajectoryMeta[] }>(await fetch('/api/v1/trajectories'))
  return r.items
}

export async function previewMotion(req: TrajectoryRequest): Promise<TrajectoryResponse> {
  return json(
    await fetch('/api/v1/motion/preview', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
    }),
  )
}

// ---- one-click console ----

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

export type TimeScale = {
  week: number
  week_mod: number
  tow: number
  datetime: string
}

export type TimeScales = {
  utc: string
  leap_seconds: number
  gps: TimeScale
  galileo: TimeScale
  bds: TimeScale
}

export async function getTimeScales(utc?: string): Promise<TimeScales> {
  const q = utc ? `?utc=${encodeURIComponent(utc)}` : ''
  return json(await fetch(`/api/v1/time/scales${q}`, { cache: 'no-store' }))
}

// ---- app/UI settings ----

export type UiSettings = {
  timezone_offset_min: number
  time_format: string
  auto_retime: boolean
  auto_signal_profile: boolean
}

export type AppSettings = {
  root: string
  host: string
  port: number
  device_serial: string
  fpga_expected_md5: string
  allow_tx: boolean
  web_dist: string
  ui: UiSettings
}

export async function getAppSettings(): Promise<AppSettings> {
  return json(await fetch('/api/v1/settings'))
}

export async function saveUiSettings(patch: Partial<UiSettings>): Promise<UiSettings> {
  return json(
    await fetch('/api/v1/settings/ui', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(patch),
    }),
  )
}

// ---- geocoding ----

export type GeoResult = {
  name: string
  lat: number
  lon: number
  type: string
}

export async function geocode(q: string): Promise<GeoResult[]> {
  const r = await json<{ items: GeoResult[]; error?: string }>(
    await fetch(`/api/v1/geocode?q=${encodeURIComponent(q)}`),
  )
  return r.items
}

// ---- storage / cleanup ----

export type StoragePolicy = {
  auto_clean: boolean
  sweep_interval_min: number
  min_free_gb: number
  max_total_gb: number
  max_age_days: number
  keep_newest: number
  keep_iq_newest: number
  purge_iq_after_hours: number
  keep_live: number
  clean_shm: boolean
  tmp_max_age_hours?: number
  prune_ephemeris_days?: number
  keep_ephemeris?: number
}

export type StorageDisk = {
  path: string
  total_gb: number
  used_gb: number
  free_gb: number
  percent: number
}

export type StorageJobEntry = {
  id: string
  dir: string
  path: string
  kind: 'job' | 'live' | 'stray'
  name: string
  mode: string
  state: string
  created_at: string
  age_hours: number
  size_bytes: number
  iq_bytes: number
  meta_bytes: number
  files: number
  has_iq: boolean
  has_truth?: boolean
  iq_purged: boolean
  protected: boolean
  artifacts: string[]
  params: { duration_s?: number | null; fs?: number | null; quick?: boolean }
}

export type StorageCategory = {
  key: string
  label: string
  path: string
  bytes: number
  entries: number
}

export type CleanupAction = {
  action: string
  id: string
  path: string
  bytes: number
  reason: string
}

export type CleanupResult = {
  dry_run: boolean
  freed_bytes: number
  actions: CleanupAction[]
  disk: StorageDisk
  free_gb_after: number
  policy: StoragePolicy
}

export type StorageReport = {
  scanned_at: string
  layout?: { version: number; root: string; tmp: string; archive: string; runs: string }
  disk: StorageDisk
  shm: StorageDisk & { orphans: { path: string; bytes: number }[] }
  categories: StorageCategory[]
  totals: {
    jobs_bytes: number
    iq_bytes: number
    meta_bytes: number
    data_out_bytes: number
    archive_bytes?: number
    tmp_bytes?: number
    logs_bytes: number
  }
  jobs: StorageJobEntry[]
  policy: StoragePolicy
  warnings: string[]
  plan?: CleanupResult
}

export async function getStorageReport(): Promise<StorageReport> {
  return json(await fetch('/api/v1/storage', { cache: 'no-store' }))
}

export async function getStoragePolicy(): Promise<StoragePolicy> {
  return json(await fetch('/api/v1/storage/policy', { cache: 'no-store' }))
}

export async function saveStoragePolicy(
  patch: Partial<StoragePolicy>,
): Promise<StoragePolicy> {
  return json(
    await fetch('/api/v1/storage/policy', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(patch),
    }),
  )
}

export async function runStorageCleanup(dry_run: boolean): Promise<CleanupResult> {
  return json(
    await fetch('/api/v1/storage/cleanup', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ dry_run }),
    }),
  )
}

export async function deleteStorageJob(
  id: string,
): Promise<{ id: string; removed: boolean; freed_bytes: number }> {
  return json(await fetch(`/api/v1/storage/jobs/${encodeURIComponent(id)}`, { method: 'DELETE' }))
}

export async function purgeStorageIq(
  id: string,
): Promise<{ id: string; freed_bytes: number; entry: StorageJobEntry | null }> {
  return json(
    await fetch(`/api/v1/storage/jobs/${encodeURIComponent(id)}/iq`, { method: 'POST' }),
  )
}
