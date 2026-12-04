import { describe, expect, it } from 'vitest'
import {
  GLONASS_FDMA_RANGE_MHZ,
  WIDEBAND_SPLIT_MHZ,
  rfBandPlan,
} from '../rfBand'

const L1_HZ = 1_575_420_000
const B1I_HZ = 1_561_098_000

describe('rfBandPlan', () => {
  it('centres a single-carrier GPS L1 on the tuned frequency', () => {
    const plan = rfBandPlan({ signal: 'GPS L1 C/A', freqHz: L1_HZ, fsHz: 2_500_000 })
    expect(plan.centerMhz).toBeCloseTo(1575.42, 6)
    expect(plan.bwMhz).toBeCloseTo(2.5, 6)
    expect(plan.lobes).toHaveLength(1)
    expect(plan.lobes[0]).toMatchObject({ label: 'L1', offsetMHz: 0 })
    expect(plan.fdmaRangeMhz).toBeNull()
    expect(plan.wideband).toBe(false)
  })

  it('labels Galileo E1 and BeiDou B1I at their own carriers', () => {
    const gal = rfBandPlan({ signal: 'Galileo E1', freqHz: L1_HZ, fsHz: 5_000_000 })
    expect(gal.label).toBe('E1')
    expect(gal.lobes[0].offsetMHz).toBe(0)

    const b1i = rfBandPlan({ signal: 'BeiDou B1I', freqHz: B1I_HZ, fsHz: 4_092_000 })
    expect(b1i.centerMhz).toBeCloseTo(1561.098, 6)
    expect(b1i.label).toBe('B1I')
    expect(b1i.lobes).toHaveLength(1)
    expect(b1i.lobes[0].offsetMHz).toBe(0)
  })

  it('reports the GLONASS FDMA spread instead of a single carrier', () => {
    const plan = rfBandPlan({ signal: 'GLONASS G1 C/A', freqHz: 1_602_000_000, fsHz: 10_000_000 })
    expect(plan.fdmaRangeMhz).toEqual(GLONASS_FDMA_RANGE_MHZ)
    expect(plan.fdmaRangeMhz).toEqual([-3.94, 3.38])
    expect(plan.lobes[0].label).toContain('FDMA')
  })

  it('splits the wideband profile at -7.161 / +7.161 MHz', () => {
    const plan = rfBandPlan({
      signal: 'Multi Wideband (BDS+GPS+GAL)',
      freqHz: 1_568_259_000,
      fsHz: 20_460_000,
      mcrHz: 50_000_000,
    })
    expect(plan.wideband).toBe(true)
    expect(plan.centerMhz).toBeCloseTo(1568.259, 6)
    expect(plan.bwMhz).toBeCloseTo(20.46, 6)
    expect(plan.mcrMhz).toBeCloseTo(50, 6)
    expect(plan.mcrRatio).toBeCloseTo(0.4092, 4)
    expect(plan.lobes.map((l) => [l.label, l.offsetMHz])).toEqual([
      ['B1I', -WIDEBAND_SPLIT_MHZ],
      ['L1/E1', WIDEBAND_SPLIT_MHZ],
    ])
    expect(plan.lobes.map((l) => l.offsetMHz)).toEqual([-7.161, 7.161])
  })

  it('carries atmospheric models through and tolerates a zero frequency', () => {
    const plan = rfBandPlan({
      signal: 'GPS L1 C/A',
      freqHz: 0,
      fsHz: 0,
      ionoModel: 'klobuchar',
      tropoModel: 'saastamoinen',
    })
    expect(plan.centerMhz).toBe(0)
    expect(plan.bwMhz).toBe(0)
    expect(plan.mcrRatio).toBeNull()
    expect(plan.ionoModel).toBe('klobuchar')
    expect(plan.tropoModel).toBe('saastamoinen')
  })
})
