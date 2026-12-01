/**
 * RF link mode: which gain chain the bench is currently wired for.
 *
 * The saved signal profiles default to 45 dB (near-field, no attenuation).  A
 * shielded/conducted bench needs 85 dB (89.75 dB for the long B1I runs), so
 * switching signals must not silently drop the operator back to 45 dB and turn
 * a valid run into "0 observed satellites".
 */
export type RfLinkMode = 'shield_box' | 'near_field'

export const RF_LINK_MODE_STORAGE_KEY = 'gnss.rfLinkMode'

export type RfLinkModeMeta = {
  id: RfLinkMode
  label: string
  short: string
  gain: number
  longRunSignal: string | null
  longRunGain: number
  hint: string
}

export const RF_LINK_MODES: Record<RfLinkMode, RfLinkModeMeta> = {
  shield_box: {
    id: 'shield_box',
    label: '屏蔽箱传导',
    short: '屏蔽箱',
    gain: 85,
    longRunSignal: 'BeiDou B1I',
    longRunGain: 89.75,
    hint: '屏蔽箱/传导链路默认 85 dB；BeiDou B1I 长跑沿用 89.75 dB。切换信号会保持链路增益。',
  },
  near_field: {
    id: 'near_field',
    label: '近场直连',
    short: '近场',
    gain: 45,
    longRunSignal: null,
    longRunGain: 45,
    hint: '近场无衰减链路默认 45 dB，避免接收机前端饱和。',
  },
}

export function isRfLinkMode(value: unknown): value is RfLinkMode {
  return value === 'shield_box' || value === 'near_field'
}

export function readRfLinkMode(
  storage?: Pick<Storage, 'getItem'> | null,
): RfLinkMode {
  try {
    const raw = (storage ?? globalThis.localStorage)?.getItem(RF_LINK_MODE_STORAGE_KEY)
    return isRfLinkMode(raw) ? raw : 'near_field'
  } catch {
    return 'near_field'
  }
}

export function writeRfLinkMode(
  mode: RfLinkMode,
  storage?: Pick<Storage, 'setItem'> | null,
): void {
  try {
    ;(storage ?? globalThis.localStorage)?.setItem(RF_LINK_MODE_STORAGE_KEY, mode)
  } catch {
    // Storage can be unavailable (private mode); the in-memory choice still works.
  }
}

/** Gain the current link mode wants for a signal. */
export function linkGainFor(mode: RfLinkMode, signal: string): number {
  const meta = RF_LINK_MODES[mode] ?? RF_LINK_MODES.near_field
  if (meta.longRunSignal && signal === meta.longRunSignal) return meta.longRunGain
  return meta.gain
}

/** Does this profile gain contradict the selected physical chain? */
export function linkGainMismatch(mode: RfLinkMode, signal: string, gain: number): boolean {
  return Math.abs(gain - linkGainFor(mode, signal)) > 0.01
}
