const BYTE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const

const pad2 = (n: number): string => String(n).padStart(2, '0')

export function formatBytes(n?: number): string {
  if (!n || !Number.isFinite(n) || n <= 0) return '0 B'
  let value = n
  let index = 0
  while (value >= 1024 && index < BYTE_UNITS.length - 1) {
    value /= 1024
    index += 1
  }
  const digits = index === 0 || value >= 100 ? 0 : 1
  return `${value.toFixed(digits)} ${BYTE_UNITS[index]}`
}

export function fmtUtc(iso: string | null | undefined): string {
  if (!iso) return '—'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  return `${d.toISOString().slice(0, 19).replace('T', ' ')} UTC`
}

export function fmtOffset(iso: string | null | undefined, offsetMin: number): string {
  if (!iso) return '—'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  const shifted = new Date(d.getTime() + offsetMin * 60_000)
  return `${shifted.getUTCFullYear()}-${pad2(shifted.getUTCMonth() + 1)}-${pad2(
    shifted.getUTCDate(),
  )} ${pad2(shifted.getUTCHours())}:${pad2(shifted.getUTCMinutes())}:${pad2(
    shifted.getUTCSeconds(),
  )}`
}

export function fmtOffsetLabel(offsetMin: number): string {
  const sign = offsetMin >= 0 ? '+' : '-'
  const abs = Math.abs(offsetMin)
  const h = Math.floor(abs / 60)
  const m = abs % 60
  return m ? `UTC${sign}${h}:${pad2(m)}` : `UTC${sign}${h}`
}

export function formatTime(value?: string | null, offsetMin?: number): string {
  if (!value) return '—'
  const d = new Date(value)
  if (Number.isNaN(d.getTime())) return value
  if (typeof offsetMin === 'number') {
    return fmtOffset(value, offsetMin)
  }
  return d.toLocaleString('zh-CN', { hour12: false })
}

export function toLocalInput(iso: string, offsetMin = 480): string {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  const shifted = new Date(d.getTime() + offsetMin * 60_000)
  return `${shifted.getUTCFullYear()}-${pad2(shifted.getUTCMonth() + 1)}-${pad2(
    shifted.getUTCDate(),
  )}T${pad2(shifted.getUTCHours())}:${pad2(shifted.getUTCMinutes())}:${pad2(
    shifted.getUTCSeconds(),
  )}`
}

export function isoFromLocal(value: string, offsetMin = 480): string {
  if (!value) return ''
  const m = value.match(/^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?/)
  if (!m) return ''
  const ms = Date.UTC(
    Number(m[1]),
    Number(m[2]) - 1,
    Number(m[3]),
    Number(m[4]),
    Number(m[5]),
    Number(m[6] ?? 0),
  )
  return new Date(ms - offsetMin * 60_000).toISOString()
}

export function fmtTow(tow: number): string {
  return `${tow.toFixed(1)} s`
}

export function fmtRateMsps(fsHz: number): string {
  if (!Number.isFinite(fsHz) || fsHz <= 0) return '0 Msps'
  const msps = fsHz / 1_000_000
  const formatted = Number(msps.toFixed(3)).toString()
  return `${formatted} Msps`
}

export const CONSTELLATION_META: Record<
  string,
  { label: string; order: number; dot: string; color: string }
> = {
  GPS: { label: 'GPS', order: 0, dot: 'gps', color: '#2563eb' },
  Galileo: { label: 'Galileo', order: 1, dot: 'galileo', color: '#7c3aed' },
  BeiDou: { label: 'BeiDou 北斗', order: 2, dot: 'beidou', color: '#0891b2' },
  GLONASS: { label: 'GLONASS', order: 3, dot: 'glonass', color: '#ea580c' },
  QZSS: { label: 'QZSS', order: 4, dot: 'qzss', color: '#ca8a04' },
  Multi: { label: '多星座合路 (1575.42 MHz)', order: 5, dot: 'multi', color: '#0d9488' },
  NavIC: { label: 'NavIC', order: 6, dot: 'navic', color: '#16a34a' },
  SBAS: { label: 'SBAS', order: 7, dot: 'sbas', color: '#475569' },
}

export const SIGNAL_SYSTEM_ORDER: string[] = [
  'GPS',
  'Galileo',
  'BeiDou',
  'GLONASS',
  'QZSS',
  'Multi',
  'NavIC',
  'SBAS',
]

export const SIGNAL_SYSTEM_LABEL: Record<string, string> = {
  GPS: 'GPS',
  Galileo: 'Galileo',
  BeiDou: 'BeiDou 北斗',
  GLONASS: 'GLONASS',
  QZSS: 'QZSS',
  Multi: '多星座合路 (1575.42 MHz)',
  NavIC: 'NavIC',
  SBAS: 'SBAS',
}

export const JOB_STATE_META: Record<string, { label: string; color: string }> = {
  queued: { label: '排队中', color: 'default' },
  running: { label: '运行中', color: 'processing' },
  finished: { label: '已完成', color: 'success' },
  failed: { label: '失败', color: 'error' },
  stopped: { label: '已停止', color: 'warning' },
}

export const QUICK_STATE_META: Record<string, { text: string; color: string }> = {
  queued: { text: '排队', color: 'blue' },
  generating: { text: '生成信号', color: 'processing' },
  starting_tx: { text: '打开 B210', color: 'processing' },
  transmitting: { text: '正在发射', color: 'success' },
  ready: { text: '已生成', color: 'default' },
  done: { text: '已完成', color: 'success' },
  failed: { text: '失败', color: 'error' },
  stopped: { text: '已停止', color: 'default' },
  idle: { text: '空闲', color: 'default' },
}
