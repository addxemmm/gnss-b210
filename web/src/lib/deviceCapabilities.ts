import type { SdrDriverSpec } from './api'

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
