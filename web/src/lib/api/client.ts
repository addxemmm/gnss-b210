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

export async function json<T>(r: Response): Promise<T> {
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

export async function getHealth(): Promise<Health> {
  return json(await fetch('/api/v1/health', { cache: 'no-store' }))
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
