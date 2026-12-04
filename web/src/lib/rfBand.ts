import type { IonoModel, TropoModel } from './api'

/** Wideband BDS B1I / GPS L1 + GAL E1 split around 1568.259 MHz. */
export const WIDEBAND_SPLIT_MHZ = 7.161

/** GLONASS FDMA occupies k=-7..+6 around the channel centre. */
export const GLONASS_FDMA_RANGE_MHZ: [number, number] = [-3.94, 3.38]

export const RF_BAND_COLORS = {
  gps: '#38bdf8',
  galileo: '#a78bfa',
  beidou: '#10b981',
  glonass: '#f59e0b',
  qzss: '#f472b6',
  multi: '#22d3ee',
  other: '#94a3b8',
} as const

export type RfBandLobe = {
  label: string
  /** Offset from the tuned RF centre, in MHz. */
  offsetMHz: number
  color: string
}

export type RfBandPlan = {
  /** Short band label for the tuned signal (L1 / E1 / B1I / G1 ...). */
  label: string
  centerMhz: number
  /** Capture bandwidth `fs` in MHz. */
  bwMhz: number
  fsMhz: number
  mcrMhz: number | null
  /** fs / MCR, only when an MCR is known. */
  mcrRatio: number | null
  lobes: RfBandLobe[]
  /** Non-null for FDMA constellations (GLONASS G1/G2). */
  fdmaRangeMhz: [number, number] | null
  wideband: boolean
  ionoModel: IonoModel
  tropoModel: TropoModel
}

export type RfBandInput = {
  signal: string
  freqHz: number
  fsHz: number
  mcrHz?: number | null
  ionoModel?: IonoModel
  tropoModel?: TropoModel
}

function glonassBandLabel(signal: string): string {
  if (signal.includes('G2')) return 'G2 FDMA'
  if (signal.includes('G3')) return 'G3 CDMA'
  return 'G1 FDMA'
}

function singleCarrier(signal: string): { label: string; color: string } {
  if (signal.startsWith('GPS')) return { label: signal.includes('L5') ? 'L5' : 'L1', color: RF_BAND_COLORS.gps }
  if (signal.startsWith('Galileo')) {
    if (signal.includes('E5a')) return { label: 'E5a', color: RF_BAND_COLORS.galileo }
    if (signal.includes('E5b')) return { label: 'E5b', color: RF_BAND_COLORS.galileo }
    if (signal.includes('E6')) return { label: 'E6', color: RF_BAND_COLORS.galileo }
    return { label: 'E1', color: RF_BAND_COLORS.galileo }
  }
  if (signal.startsWith('BeiDou')) {
    if (signal.includes('B1I')) return { label: 'B1I', color: RF_BAND_COLORS.beidou }
    if (signal.includes('B2')) return { label: 'B2', color: RF_BAND_COLORS.beidou }
    if (signal.includes('B3')) return { label: 'B3', color: RF_BAND_COLORS.beidou }
    if (signal.includes('B1')) return { label: 'B1C', color: RF_BAND_COLORS.beidou }
    return { label: 'B1', color: RF_BAND_COLORS.beidou }
  }
  if (signal.startsWith('QZSS')) return { label: 'L1', color: RF_BAND_COLORS.qzss }
  if (signal.startsWith('NAVIC')) return { label: 'L5', color: RF_BAND_COLORS.other }
  if (signal.startsWith('SBAS')) return { label: 'L1/L5', color: RF_BAND_COLORS.other }
  return { label: signal.split(' ').slice(-1)[0] || 'RF', color: RF_BAND_COLORS.other }
}

/**
 * Pure RF band-plan metadata for the instrument band bar.
 *
 * The wideband profile combines BDS B1I (1561.098 MHz) and GPS L1 / GAL E1
 * (1575.42 MHz) around a 1568.259 MHz common centre, so the callouts are
 * `-7.161 / +7.161 MHz`.  A single-carrier profile has one lobe at 0 MHz and
 * GLONASS reports its FDMA spread instead of discrete CDMA lobes.
 */
export function rfBandPlan(input: RfBandInput): RfBandPlan {
  const { signal, freqHz, fsHz } = input
  const fsMhz = Number.isFinite(fsHz) && fsHz > 0 ? fsHz / 1e6 : 0
  const mcrHz = input.mcrHz ?? null
  const mcrMhz = mcrHz && mcrHz > 0 ? mcrHz / 1e6 : null
  const wideband = signal.startsWith('Multi Wideband')

  let label: string
  let lobes: RfBandLobe[]
  let fdmaRangeMhz: [number, number] | null = null

  if (wideband) {
    label = 'B1I + L1/E1'
    lobes = [
      { label: 'B1I', offsetMHz: -WIDEBAND_SPLIT_MHZ, color: RF_BAND_COLORS.beidou },
      { label: 'L1/E1', offsetMHz: WIDEBAND_SPLIT_MHZ, color: RF_BAND_COLORS.gps },
    ]
  } else if (signal.startsWith('GLONASS')) {
    label = glonassBandLabel(signal)
    lobes = [{ label, offsetMHz: 0, color: RF_BAND_COLORS.glonass }]
    fdmaRangeMhz = signal.includes('G3') ? null : [...GLONASS_FDMA_RANGE_MHZ]
  } else if (signal.startsWith('Multi L1')) {
    label = 'L1/E1'
    lobes = [{ label, offsetMHz: 0, color: RF_BAND_COLORS.multi }]
  } else {
    const carrier = singleCarrier(signal)
    label = carrier.label
    lobes = [{ label, offsetMHz: 0, color: carrier.color }]
  }

  return {
    label,
    centerMhz: Number.isFinite(freqHz) && freqHz > 0 ? freqHz / 1e6 : 0,
    bwMhz: fsMhz,
    fsMhz,
    mcrMhz,
    mcrRatio: mcrMhz ? fsMhz / mcrMhz : null,
    lobes,
    fdmaRangeMhz,
    wideband,
    ionoModel: input.ionoModel ?? 'off',
    tropoModel: input.tropoModel ?? 'off',
  }
}
