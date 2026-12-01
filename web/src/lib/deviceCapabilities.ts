import type { OutageWindow, SdrDriverSpec } from './api'

export type CapabilityArgs = {
  freqHz: number
  fsHz: number
  gainDb: number
  txChannel: number
  cap: SdrDriverSpec
}

/** Return human-readable reasons the selected RF parameters exceed the SDR. */
export function capabilityIssues({
  freqHz,
  fsHz,
  gainDb,
  txChannel,
  cap,
}: CapabilityArgs): string[] {
  const issues: string[] = []
  if (!Number.isFinite(freqHz) || freqHz < cap.freq_min_hz || freqHz > cap.freq_max_hz) {
    issues.push(
      `频点 ${(freqHz / 1e6).toFixed(3)} MHz 超出 ${cap.name} 的 ` +
        `${(cap.freq_min_hz / 1e6).toFixed(0)}–${(cap.freq_max_hz / 1e6).toFixed(0)} MHz`,
    )
  }
  if (
    !Number.isFinite(fsHz) ||
    fsHz < cap.sample_rate_min_hz ||
    fsHz > cap.sample_rate_max_hz
  ) {
    issues.push(
      `采样率 ${(fsHz / 1e6).toFixed(3)} Msps 超出 ${cap.name} 的 ` +
        `${(cap.sample_rate_min_hz / 1e6).toFixed(3)}–${(cap.sample_rate_max_hz / 1e6).toFixed(3)} Msps`,
    )
  }
  if (!Number.isFinite(gainDb) || gainDb < cap.gain_min_db || gainDb > cap.gain_max_db) {
    issues.push(
      `增益 ${gainDb} dB 超出 ${cap.name} 的 ${cap.gain_min_db}–${cap.gain_max_db} dB`,
    )
  }
  if (!Number.isInteger(txChannel) || txChannel < 0 || txChannel >= cap.tx_channels) {
    issues.push(`${cap.name} 只有 ${cap.tx_channels} 个 TX 通道，不能选择 CH${txChannel}`)
  }
  return issues
}

/** Clamp a requested gain into the driver range. */
export function clampGain(gain: number, cap: SdrDriverSpec | null | undefined): number {
  if (!cap) return gain
  return Math.min(cap.gain_max_db, Math.max(cap.gain_min_db, gain))
}

/** Sample-rate choices shown in the console defaults modal. */
export const SAMPLE_RATE_OPTIONS = [
  { value: 2_046_000, label: '2.046 Msps（GPS L1C/L2C / BeiDou B1C）' },
  { value: 2_500_000, label: '2.5 Msps（GPS / Galileo / Multi L1 合路）' },
  { value: 4_092_000, label: '4.092 Msps（BeiDou B1I / B2I）' },
  { value: 5_000_000, label: '5 Msps（Multi L1 合路）' },
  { value: 10_000_000, label: '10 Msps（GLONASS G1 / G2）' },
  { value: 20_460_000, label: '20.46 Msps（L5/E5a/E5b/B3I/B2a/B2b · MCR 40.92 MHz）' },
  { value: 25_000_000, label: '25 Msps（Multi Wideband B1I+L1+E1 · MCR 50 MHz）' },
] as const

/** Multi Wideband (B1I + L1 + E1) digital-composite requirements. */
export const WIDEBAND = {
  centerMhz: 1568.259,
  minFsHz: 20_460_000,
  preferredFsHz: 25_000_000,
  mcrHz: 50_000_000,
  minShmGb: 13,
} as const

export function isWidebandSignal(signal: string): boolean {
  return signal.startsWith('Multi Wideband')
}

/**
 * Signal-specific RF checks that the generic driver bounds cannot express.
 * Blockers stop the launch; warnings are surfaced but allow a disk fallback.
 */
export function widebandChecks(args: {
  signal: string
  fsHz: number
  shmFreeGb?: number | null
  cap: SdrDriverSpec | null | undefined
}): { blockers: string[]; warnings: string[] } {
  const { signal, fsHz, shmFreeGb, cap } = args
  if (!isWidebandSignal(signal)) return { blockers: [], warnings: [] }
  const blockers: string[] = []
  const warnings: string[] = []
  if (!Number.isFinite(fsHz) || fsHz < WIDEBAND.minFsHz) {
    blockers.push(
      `宽带合路 ${signal} 至少需要 ${WIDEBAND.minFsHz / 1e6} Msps（B1I -7.161 MHz + L1/E1 +7.161 MHz）`,
    )
  }
  if (fsHz >= WIDEBAND.preferredFsHz && cap?.supports_mcr && cap.mcr_max_hz != null) {
    if (cap.mcr_max_hz < WIDEBAND.mcrHz) {
      blockers.push(
        `25 Msps 需要 MCR ${WIDEBAND.mcrHz / 1e6} MHz，` +
          `${cap.name} 上限 ${cap.mcr_max_hz / 1e6} MHz`,
      )
    }
  }
  if (typeof shmFreeGb === 'number' && shmFreeGb < WIDEBAND.minShmGb) {
    warnings.push(
      `/dev/shm 仅 ${shmFreeGb.toFixed(1)} GB（<${WIDEBAND.minShmGb} GB）：` +
        '高速流将回落到磁盘 tmp/ 并可能触发 underflow',
    )
  }
  return { blockers, warnings }
}


/**
 * Parse comma- or whitespace-separated `start:end` outage windows (in seconds).
 * Empty / whitespace-only strings yield an empty list with no error.
 */
export function parseOutageWindows(raw: string): {
  windows: OutageWindow[]
  error?: string
} {
  const trimmed = raw.trim()
  if (!trimmed) return { windows: [] }
  const tokens = trimmed.split(/[\s,;]+/).filter(Boolean)
  const windows: OutageWindow[] = []
  for (const tok of tokens) {
    const parts = tok.split(':')
    if (parts.length !== 2 || !parts[0] || !parts[1]) {
      return { windows: [], error: `遮挡窗口格式无效「${tok}」，需为 开始秒:结束秒（如 90:105）` }
    }
    const start_s = Number(parts[0])
    const end_s = Number(parts[1])
    if (!Number.isFinite(start_s) || !Number.isFinite(end_s) || start_s < 0 || end_s <= start_s) {
      return {
        windows: [],
        error: `遮挡窗口「${tok}」须满足 0 ≤ 开始 < 结束`,
      }
    }
    windows.push({ start_s, end_s })
  }
  return { windows }
}
