import { describe, expect, it } from 'vitest'
import { signalReadiness } from '../signalReadiness'

describe('signal readiness tags', () => {
  it('marks the four UB482/Mi 10 primary signals as hardware verified', () => {
    for (const sig of ['GPS L1 C/A', 'Galileo E1', 'BeiDou B1I', 'GLONASS G1 C/A']) {
      expect(signalReadiness(sig).key).toBe('hardware')
      expect(signalReadiness(sig).label).toBe('主真机已通')
    }
  })

  it('no longer marks Galileo E1 as phone-only', () => {
    expect(signalReadiness('Galileo E1').key).not.toBe('phone')
  })

  it('marks composite signals as multi-constellation capable', () => {
    expect(signalReadiness('Multi L1 (GPS+GAL)').label).toBe('合播支持')
    expect(signalReadiness('Multi L1 (GPS+GAL+QZSS)').label).toBe('合播支持')
    expect(signalReadiness('Multi Wideband (BDS+GPS+GAL)').label).toBe('合播支持')
  })

  it('marks self-check-only signals and planned ones', () => {
    expect(signalReadiness('GPS L1C').key).toBe('offline')
    expect(signalReadiness('BeiDou B3I').key).toBe('offline')
    expect(signalReadiness('GLONASS G2 C/A').key).toBe('offline')
    expect(signalReadiness('SBAS L1/L5').key).toBe('planned')
  })
})
