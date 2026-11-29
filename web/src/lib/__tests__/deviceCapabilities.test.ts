import { describe, expect, it } from 'vitest'
import type { SdrDriverSpec } from '../api'
import { capabilityIssues, clampGain } from '../deviceCapabilities'

const B210: SdrDriverSpec = {
  id: 'uhd_b210',
  name: 'Ettus USRP B210',
  cli_driver: 'uhd',
  status: 'active',
  freq_min_hz: 50e6,
  freq_max_hz: 6e9,
  max_bw_hz: 56e6,
  sample_rate_min_hz: 200e3,
  sample_rate_max_hz: 61.44e6,
  mcr_min_hz: 40e6,
  mcr_max_hz: 61.44e6,
  tx_channels: 2,
  shared_tx_lo: true,
  gain_min_db: 0,
  gain_max_db: 89.75,
  requires_fpga_md5: true,
  serial_whitelist: true,
  supports_mcr: true,
  notes: '',
}

describe('capabilityIssues', () => {
  it('accepts a valid B210 configuration', () => {
    expect(
      capabilityIssues({ freqHz: 1575.42e6, fsHz: 2.5e6, gainDb: 45, txChannel: 0, cap: B210 }),
    ).toEqual([])
  })

  it('rejects out-of-range frequency, sample rate, gain and channel', () => {
    const issues = capabilityIssues({
      freqHz: 10e6,
      fsHz: 100e6,
      gainDb: 95,
      txChannel: 2,
      cap: B210,
    })
    expect(issues).toHaveLength(4)
    expect(issues.join(' ')).toContain('超出')
    expect(issues.join(' ')).toContain('TX 通道')
  })

  it('clamps gain into the driver range', () => {
    expect(clampGain(95, B210)).toBe(89.75)
    expect(clampGain(-5, B210)).toBe(0)
    expect(clampGain(45, B210)).toBe(45)
    expect(clampGain(45, null)).toBe(45)
  })
})
