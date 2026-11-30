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
