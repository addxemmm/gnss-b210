/**
 * One-click experiment scenarios for the task console.
 *
 * Each entry is pure data: the console applies it atomically (point/route,
 * signal, fs, motion, climb, outage) while keeping every field editable
 * afterwards.  Keep coordinates/timing in sync with docs/testing/EVIDENCE_LOG.md.
 */
export type ScenarioMode = 'static' | 'route'

export type ScenarioPoint = { lat: number; lon: number; alt: number }

export type ScenarioPreset = {
  id: string
  label: string
  emoji: string
  hint: string
  mode: ScenarioMode
  point: ScenarioPoint
  waypoints?: Array<{ lat: number; lon: number }>
  preset?: string
  signal: string
  fs?: number
  duration_s?: number
  loop?: boolean
  speed_mps?: number
  stop_at_end_s?: number
  climb_m?: number
  outage?: string
  qzss_ignore_health?: boolean
  gal_max_sat?: number
  route_hold_s?: number
  /** Refuse to launch when /dev/shm free space is below this (GB). */
  min_shm_gb?: number
  /** Explicit TX gain; when omitted the persisted link mode decides. */
  gain?: number
}

export const SCENARIO_PRESETS: ScenarioPreset[] = [
  {
    id: 'nairobi_stop_go',
    label: '内罗毕·城市走停',
    emoji: '🚗',
    hint: 'Nairobi 城市走停路线（car_city），屏蔽箱双机 MTBF 基线',
    mode: 'route',
    point: { lat: -1.2864, lon: 36.8172, alt: 1795 },
    waypoints: [
      { lat: -1.2864, lon: 36.8172 },
      { lat: -1.3006, lon: 36.826 },
    ],
    preset: 'car_city',
    signal: 'GPS L1 C/A',
    fs: 2_500_000,
    duration_s: 300,
    loop: true,
    stop_at_end_s: 20,
  },
  {
    id: 'beijing_b1i',
    label: '北京·B1I',
    emoji: '🛰️',
    hint: 'Beijing 静态 BeiDou B1I，4.092 Msps / MCR 40.92 MHz',
    mode: 'static',
    point: { lat: 39.9042, lon: 116.4074, alt: 50 },
    signal: 'BeiDou B1I',
    fs: 4_092_000,
    duration_s: 90,
    loop: true,
  },
  {
    id: 'beijing_gal_e1',
    label: '北京·Galileo E1',
    emoji: '🛰️',
    hint: 'Beijing Galileo E1-only，5 Msps / 12 星 / 120 s 起跑保持（M9-3 动态转正）',
    mode: 'route',
    point: { lat: 39.9042, lon: 116.4074, alt: 50 },
    waypoints: [
      { lat: 39.9042, lon: 116.4074 },
      { lat: 39.9109, lon: 116.4204 },
    ],
    preset: 'car_city',
    signal: 'Galileo E1',
    fs: 5_000_000,
    duration_s: 400,
    loop: true,
    stop_at_end_s: 30,
    gal_max_sat: 12,
    route_hold_s: 120,
  },
  {
    id: 'tokyo_qzss_multi',
    label: '东京·QZSS 合播',
    emoji: '🗼',
    hint: 'Tokyo Multi L1 (GPS+GAL+QZSS)，5 Msps，台架强制 QZSS 健康位',
    mode: 'static',
    point: { lat: 35.6762, lon: 139.6503, alt: 40 },
    signal: 'Multi L1 (GPS+GAL+QZSS)',
    fs: 5_000_000,
    duration_s: 120,
    loop: true,
    qzss_ignore_health: true,
  },
  {
    id: 'moscow_glo',
    label: '莫斯科·GLO',
    emoji: '🧭',
    hint: 'Moscow 静态 GLONASS G1 C/A，10 Msps FDMA',
    mode: 'static',
    point: { lat: 55.7558, lon: 37.6173, alt: 150 },
    signal: 'GLONASS G1 C/A',
    fs: 10_000_000,
    duration_s: 90,
    loop: true,
  },
  {
    id: 'highway_900s',
    label: '900s 高速巡航',
    emoji: '🛣️',
    hint: '21 km 高速路线（car_highway, 25 m/s），900 s 持续发射',
    mode: 'route',
    point: { lat: -1.2864, lon: 36.8172, alt: 1795 },
    waypoints: [
      { lat: -1.2864, lon: 36.8172 },
      { lat: -1.15, lon: 36.95 },
    ],
    preset: 'car_highway',
    signal: 'GPS L1 C/A',
    fs: 2_500_000,
    duration_s: 900,
    loop: true,
    speed_mps: 25,
  },
  {
    id: 'tunnel_outage',
    label: '隧道遮挡 210:230',
    emoji: '🚇',
    hint: '城市路线 + --outage 210:230，验证停滞期与出隧道重捕',
    mode: 'route',
    point: { lat: -1.2864, lon: 36.8172, alt: 1795 },
    waypoints: [
      { lat: -1.2864, lon: 36.8172 },
      { lat: -1.3006, lon: 36.826 },
    ],
    preset: 'car_city',
    signal: 'GPS L1 C/A',
    fs: 2_500_000,
    duration_s: 300,
    loop: true,
    outage: '210:230',
  },
  {
    id: 'climb_200m',
    label: '200m 平滑爬坡',
    emoji: '⛰️',
    hint: '9 km 路线 + climb_m=200，检查高程通道与 Up 速度',
    mode: 'route',
    point: { lat: -1.2864, lon: 36.8172, alt: 1795 },
    waypoints: [
      { lat: -1.2864, lon: 36.8172 },
      { lat: -1.22, lon: 36.86 },
    ],
    preset: 'car_highway',
    signal: 'GPS L1 C/A',
    fs: 2_500_000,
    duration_s: 240,
    loop: true,
    climb_m: 200,
  },
  {
    id: 'wideband_b1i_l1_e1',
    label: '宽带 B1I+L1+E1',
    emoji: '📶',
    hint: '1568.259 MHz 宽带静态合路，20.46 Msps / MCR 40.92 MHz / 屏蔽箱 89.75 dB',
    mode: 'static',
    point: { lat: -1.2864, lon: 36.8172, alt: 1795 },
    signal: 'Multi Wideband (BDS+GPS+GAL)',
    fs: 20_460_000,
    duration_s: 120,
    loop: true,
    min_shm_gb: 13,
    gain: 89.75,
  },
  {
    id: 'wideband_dynamic_20m',
    label: '宽带三维动态 (20.46M)',
    emoji: '🚀',
    hint: '北京 1.2 km 走停 + 120 s 保持，20.46 Msps / MCR 40.92 / 屏蔽箱 89.75 dB',
    mode: 'route',
    point: { lat: 39.9042, lon: 116.4074, alt: 50 },
    waypoints: [
      { lat: 39.9042, lon: 116.4074 },
      { lat: 39.9109, lon: 116.4204 },
    ],
    preset: 'car_city',
    signal: 'Multi Wideband (BDS+GPS+GAL)',
    fs: 20_460_000,
    duration_s: 400,
    loop: true,
    stop_at_end_s: 30,
    gal_max_sat: 6,
    route_hold_s: 120,
    min_shm_gb: 13,
    gain: 89.75,
  },
]

export function scenarioById(id: string): ScenarioPreset | undefined {
  return SCENARIO_PRESETS.find((p) => p.id === id)
}
