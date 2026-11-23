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
  const r = await fetch('/api/v1/health', { cache: 'no-store' })
  if (!r.ok) throw new Error(`health ${r.status}`)
  return r.json()
}
