/**
 * Per-signal hardware readiness shown as micro-tags in the signal dropdown.
 * Mirrors docs/tracking/status.json + BACKLOG Wave 6/7 evidence.
 */
export type ReadinessKey = 'hardware' | 'phone' | 'multi' | 'offline' | 'planned'

export type SignalReadiness = {
  key: ReadinessKey
  label: string
  color: string
  title: string
}

const HARDWARE_VERIFIED = new Set(['GPS L1 C/A', 'Galileo E1', 'BeiDou B1I', 'GLONASS G1 C/A'])
const PHONE_ONLY = new Set<string>([])
const SELF_CHECK_ONLY = new Set([
  'GPS L1C',
  'GPS L2C',
  'GPS L5',
  'BeiDou B2I',
  'BeiDou B1C',
  'BeiDou B2a',
  'BeiDou B2b',
  'BeiDou B3I',
  'Galileo E5a',
  'Galileo E5b',
  'GLONASS G2 C/A',
])

export function signalReadiness(signal: string): SignalReadiness {
  if (signal.startsWith('Multi Wideband')) {
    return {
      key: 'multi',
      label: '合播支持',
      color: 'cyan',
      title: 'UB482 已过 B1I 宽带链；GPS/GAL 链依赖 M8-3c 网格修复与 20.46/25 Msps uf=0',
    }
  }
  if (signal.startsWith('Multi ')) {
    return {
      key: 'multi',
      label: '合播支持',
      color: 'cyan',
      title: '单 B210 同频合路已验证（GNSS-SDR 双链 / UB482 动态与遮挡）',
    }
  }
  if (HARDWARE_VERIFIED.has(signal)) {
    return {
      key: 'hardware',
      label: '主真机已通',
      color: 'green',
      title: 'UB482 + Mi 10 + GNSS-SDR 均已验证（详见 EVIDENCE_LOG）',
    }
  }
  if (PHONE_ONLY.has(signal)) {
    return {
      key: 'phone',
      label: '手机已通',
      color: 'blue',
      title: 'Mi 10 与 GNSS-SDR 通过；UB482 需借 Multi L1 合播带起',
    }
  }
  if (SELF_CHECK_ONLY.has(signal)) {
    return {
      key: 'offline',
      label: '离线/自检',
      color: 'gold',
      title: '自研合成与离线接收链通过；现有 3 台硬件无独立接收能力',
    }
  }
  return {
    key: 'planned',
    label: '规划中',
    color: 'default',
    title: '尚未实现或需要新硬件（M6）',
  }
}
