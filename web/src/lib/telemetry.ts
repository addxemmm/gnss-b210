/**
 * Client-side helpers for the live TX log / telemetry display.
 *
 * The backend parses tx.log into `underflows` / `tx_rate_msps`; these helpers
 * keep the same grammar available to the log drawer and are unit-tested so the
 * highlight rules do not drift from the UI.
 */
export type TxTelemetry = {
  underflows?: number
  rateMsps?: number
  sentS?: number
  sourceStalls?: number
  gainOnline?: number
}

const PROGRESS_RE = /progress:\s*([0-9.]+)\s*s\s*\//
const UNDERFLOW_RE = /underflows=(\d+)/
const STALLS_RE = /(?:source_)?stalls=(\d+)/
const GAIN_RE = /\[control\] set_tx_gain=([0-9.]+)/
const RATE_RE = /([0-9]+(?:\.[0-9]+)?)\s*Msps/

export function parseTxLogLine(line: string): TxTelemetry | null {
  const progress = PROGRESS_RE.exec(line)
  const uf = UNDERFLOW_RE.exec(line)
  const stalls = STALLS_RE.exec(line)
  const gain = GAIN_RE.exec(line)
  if (!progress && !uf && !stalls && !gain) return null
  const out: TxTelemetry = {}
  if (progress) out.sentS = Number(progress[1])
  if (uf) out.underflows = Number(uf[1])
  if (stalls) out.sourceStalls = Number(stalls[1])
  if (gain) out.gainOnline = Number(gain[1])
  const rate = RATE_RE.exec(line)
  if (rate) out.rateMsps = Number(rate[1])
  return out
}

/** Last telemetry wins, but absent keys keep the previous value. */
export function mergeTelemetry(
  previous: TxTelemetry | null,
  next: TxTelemetry | null,
): TxTelemetry | null {
  if (!next) return previous
  if (!previous) return next
  return {
    ...previous,
    ...(next.sentS !== undefined ? { sentS: next.sentS } : {}),
    ...(next.underflows !== undefined ? { underflows: next.underflows } : {}),
    ...(next.rateMsps !== undefined ? { rateMsps: next.rateMsps } : {}),
    ...(next.sourceStalls !== undefined ? { sourceStalls: next.sourceStalls } : {}),
    ...(next.gainOnline !== undefined ? { gainOnline: next.gainOnline } : {}),
  }
}

export type LogLineKind = 'error' | 'warn' | 'underflow' | 'info' | 'normal'

export function classifyLogLine(line: string): LogLineKind {
  const lower = line.toLowerCase()
  if (lower.includes('[control]')) return 'info'
  if (lower.includes('underflow')) return 'underflow'
  if (/\berror\b|traceback|exception|failed|exit code/.test(lower)) return 'error'
  if (/\bwarn(ing)?\b|note:/.test(lower)) return 'warn'
  if (lower.startsWith('$ ') || lower.startsWith('===')) return 'info'
  return 'normal'
}

export type ShmTone = 'ok' | 'warn' | 'none'
export const SHM_WARN_GB = 13

export function shmTone(freeGb: number | null | undefined): ShmTone {
  if (typeof freeGb !== 'number' || !Number.isFinite(freeGb)) return 'none'
  return freeGb < SHM_WARN_GB ? 'warn' : 'ok'
}

export function underflowTone(count: number | null | undefined): ShmTone {
  if (typeof count !== 'number' || !Number.isFinite(count)) return 'none'
  return count > 0 ? 'warn' : 'ok'
}
