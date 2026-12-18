import type { ElevCn0Model } from './api'

/** M15-2 physical-layer impairment state shared by the hook and the panel. */
export type ImpairmentState = {
  elevCn0Model: ElevCn0Model
  maskSectors: string[]
  multipath: string
  jammers: string[]
}

export type ImpairmentControls = ImpairmentState & {
  activeCount: number
  error: string | null
  setElevCn0Model: (v: ElevCn0Model) => void
  setMaskSectors: (v: string[]) => void
  setMultipath: (v: string) => void
  setJammers: (v: string[]) => void
}

export type ImpairmentPresetId = 'urban_canyon' | 'dual_jammer' | 'two_ray' | 'clear'

export type ImpairmentPreset = {
  id: ImpairmentPresetId
  label: string
  /** Fields set by the chip; omitted fields keep their current value. */
  patch: Partial<ImpairmentState>
}

export const IMPAIRMENT_PRESETS: ReadonlyArray<ImpairmentPreset> = [
  {
    id: 'urban_canyon',
    label: '城市峡谷',
    patch: {
      elevCn0Model: 'hemisphere',
      maskSectors: ['330:30:40', '150:210:40'],
    },
  },
  {
    id: 'dual_jammer',
    label: '双阶干扰',
    patch: {
      jammers: ['band:0:12:85:110', 'band:0:22:135:160'],
    },
  },
  {
    id: 'two_ray',
    label: '2-Ray 多径',
    patch: {
      multipath: '0.5:6:0.2',
    },
  },
  {
    id: 'clear',
    label: '清空全部',
    patch: {
      elevCn0Model: 'off',
      maskSectors: [],
      multipath: '',
      jammers: [],
    },
  },
]

/** Apply a one-click preset; chips merge their fields, `clear` resets all. */
export function applyImpairmentPreset(
  state: ImpairmentState,
  id: ImpairmentPresetId,
): ImpairmentState {
  const preset = IMPAIRMENT_PRESETS.find((item) => item.id === id)
  if (!preset) return state
  return {
    elevCn0Model: preset.patch.elevCn0Model ?? state.elevCn0Model,
    maskSectors: [...(preset.patch.maskSectors ?? state.maskSectors)],
    multipath: preset.patch.multipath ?? state.multipath,
    jammers: [...(preset.patch.jammers ?? state.jammers)],
  }
}

const NUM = /^[-+]?(?:\d+(?:\.\d*)?|\.\d+)$/

function parseNum(token: string): number | null {
  const raw = token.trim()
  if (!NUM.test(raw)) return null
  const value = Number(raw)
  return Number.isFinite(value) ? value : null
}

/** Split a comma / Chinese-comma / newline separated list of impairment specs. */
export function splitList(raw: string): string[] {
  return raw
    .split(/[,，\n\r]/)
    .map((s) => s.trim())
    .filter(Boolean)
}

/** `AZ1:AZ2:MIN_ELEV_DEG`, e.g. `330:30:40`. Returns an error message or null. */
export function validateMaskSector(raw: string): string | null {
  const value = raw.trim()
  if (!value) return '扇区掩码不能为空（格式 AZ1:AZ2:MIN_ELEV_DEG，如 330:30:40）'
  const parts = value.split(':')
  if (parts.length !== 3) {
    return '扇区掩码需 3 段：AZ1:AZ2:MIN_ELEV_DEG（如 330:30:40）'
  }
  const az1 = parseNum(parts[0])
  const az2 = parseNum(parts[1])
  const elev = parseNum(parts[2])
  if (az1 == null || az2 == null || elev == null) {
    return '扇区掩码三段必须都是数字（如 330:30:40）'
  }
  if (az1 < 0 || az1 > 360 || az2 < 0 || az2 > 360) {
    return '方位角需在 0–360° 之间'
  }
  if (elev < 0 || elev > 90) {
    return '最小仰角需在 0–90° 之间'
  }
  return null
}

/** `DELAY_CHIPS:ATTEN_DB:DOPP_HZ`, e.g. `0.5:6:0.2`. Returns an error or null. */
export function validateMultipath(raw: string): string | null {
  const value = raw.trim()
  if (!value) return null
  const parts = value.split(':')
  if (parts.length !== 3) {
    return '多径需 3 段：DELAY_CHIPS:ATTEN_DB:DOPP_HZ（如 0.5:6:0.2）'
  }
  const delay = parseNum(parts[0])
  const atten = parseNum(parts[1])
  const doppler = parseNum(parts[2])
  if (delay == null || atten == null || doppler == null) {
    return '多径三段必须都是数字（如 0.5:6:0.2）'
  }
  if (delay <= 0) return '多径延迟需 > 0 chip'
  if (atten < 0) return '多径衰减需 ≥ 0 dB'
  return null
}

/** `cw|band:OFFSET_HZ:JSR_DB:START_S:END_S`, e.g. `band:0:18:45:65`. */
export function validateJammer(raw: string): string | null {
  const value = raw.trim()
  if (!value) return '干扰条目不能为空（格式 cw|band:OFFSET_HZ:JSR_DB:START_S:END_S）'
  const parts = value.split(':')
  if (parts.length !== 5) {
    return '干扰需 5 段：cw|band:OFFSET_HZ:JSR_DB:START_S:END_S（如 band:0:18:45:65）'
  }
  const kind = parts[0].trim().toLowerCase()
  if (kind !== 'cw' && kind !== 'band') return '干扰类型需为 cw 或 band'
  const offset = parseNum(parts[1])
  const jsr = parseNum(parts[2])
  const start = parseNum(parts[3])
  const end = parseNum(parts[4])
  if (offset == null || jsr == null || start == null || end == null) {
    return '干扰偏移/干信比/起止秒必须都是数字'
  }
  if (start < 0) return '干扰起始秒需 ≥ 0'
  if (start >= end) return '干扰结束秒需大于起始秒'
  return null
}

/** Validate a whole stored list; returns the first problem with its 1-based index. */
export function validateList(items: string[], kind: 'mask' | 'jammer'): string | null {
  for (let i = 0; i < items.length; i += 1) {
    const err = kind === 'mask' ? validateMaskSector(items[i]) : validateJammer(items[i])
    if (err) return kind === 'mask' ? `第 ${i + 1} 个扇区：${err}` : `第 ${i + 1} 个干扰：${err}`
  }
  return null
}

/** First blocking error across every impairment field, or null when valid. */
export function firstImpairmentError(state: ImpairmentState): string | null {
  if (state.elevCn0Model !== 'off' && state.elevCn0Model !== 'hemisphere') {
    return '仰角 C/N0 模型取值无效'
  }
  return validateList(state.maskSectors, 'mask') ?? validateMultipath(state.multipath) ?? validateList(state.jammers, 'jammer')
}

/** Count non-default impairments for the collapsed-card badge. */
export function activeImpairmentCount(state: ImpairmentState): number {
  return (
    (state.elevCn0Model !== 'off' ? 1 : 0) +
    state.maskSectors.length +
    (state.multipath.trim() ? 1 : 0) +
    state.jammers.length
  )
}
