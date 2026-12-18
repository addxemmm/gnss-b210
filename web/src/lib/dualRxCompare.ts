import type { DualRxReceiverSummary, DualRxResponse } from './api'

export type DualRxCompareRow = {
  key: 'ub482' | 'phone'
  receiver: string
  fix: string
  usedVisible: string
  cn0: string
  p50P95: string
  maxError: string
  agc: string
  tx: string
}

const DASH = '—'

function finiteNumber(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function pickNumber(
  rx: DualRxReceiverSummary | null | undefined,
  keys: string[],
): number | null {
  if (!rx) return null
  for (const key of keys) {
    const direct = finiteNumber(rx[key])
    if (direct != null) return direct
  }
  const nested =
    typeof rx.dynamic === 'object' && rx.dynamic !== null
      ? (rx.dynamic as Record<string, unknown>)
      : null
  if (nested) {
    for (const key of keys) {
      const value = finiteNumber(nested[key])
      if (value != null) return value
    }
  }
  return null
}

function fmt(value: number | null, digits: number): string {
  return value == null ? DASH : value.toFixed(digits)
}

function fmtInt(value: number | null): string {
  return value == null ? DASH : String(Math.round(value))
}

function fixLabel(rx: DualRxReceiverSummary | null | undefined): string {
  if (!rx) return DASH
  const mode = rx.fix_mode ?? rx.fix
  if (typeof mode === 'string' && mode.trim()) return mode.trim()
  if (typeof mode === 'number' && Number.isFinite(mode)) return `mode ${mode}`
  const fixType = finiteNumber(rx.fix_type)
  if (fixType != null) return `type ${fixType}`
  if (rx.fix_acquired === true) return '已定位'
  if (rx.fix_acquired === false) return '未定位'
  if (typeof rx.passed === 'boolean') return rx.passed ? 'PASS' : 'FAIL'
  return DASH
}

/** Distil the dual-RX summary into two compact comparison rows (UB482 / Mi 10). */
export function buildDualRxCompareRows(doc: DualRxResponse): DualRxCompareRow[] {
  const summary = doc.summary
  const underflows = finiteNumber(summary?.underflows)
  const stalls = finiteNumber(summary?.source_stalls)
  const tx = `${fmtInt(underflows)} / ${fmtInt(stalls)}`

  const make = (
    key: DualRxCompareRow['key'],
    receiver: string,
    rx: DualRxReceiverSummary | null | undefined,
  ): DualRxCompareRow => {
    const used = pickNumber(rx, ['used_svs', 'used', 'used_max'])
    const visible = pickNumber(rx, ['visible_svs', 'visible', 'visible_max'])
    const cn0 = pickNumber(rx, [
      'cn0_max_dbhz',
      'cn0_median_dbhz',
      'cn0_avg_dbhz',
      'cn0_dbhz',
      'cn0',
    ])
    const p50 = pickNumber(rx, ['p50_horizontal_m', 'p50_m', 'p50'])
    const p95 = pickNumber(rx, ['p95_horizontal_m', 'p95_m', 'p95'])
    const maxError = pickNumber(rx, [
      'max_horizontal_m',
      'max_error_m',
      'max_m',
      'max_horizontal_error_m',
    ])
    const agc = pickNumber(rx, ['agc_median_db', 'agc_db', 'agc'])
    return {
      key,
      receiver,
      fix: fixLabel(rx),
      usedVisible: `${fmtInt(used)} / ${fmtInt(visible)}`,
      cn0: fmt(cn0, 1),
      p50P95: `${fmt(p50, 2)} / ${fmt(p95, 2)}`,
      maxError: fmt(maxError, 2),
      agc: fmt(agc, 2),
      tx,
    }
  }

  return [
    make('ub482', 'Unicore UB482', summary?.ub482),
    make('phone', 'Xiaomi Mi 10', summary?.phone),
  ]
}
