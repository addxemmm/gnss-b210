import { describe, expect, it } from 'vitest'
import { SCENARIO_PRESETS, scenarioById } from '../presets'

describe('scenario presets', () => {
  it('exposes the ten requested one-click scenarios', () => {
    expect(SCENARIO_PRESETS).toHaveLength(10)
    expect(SCENARIO_PRESETS.map((p) => p.id)).toEqual([
      'nairobi_stop_go',
      'beijing_b1i',
      'beijing_gal_e1',
      'tokyo_qzss_multi',
      'moscow_glo',
      'highway_900s',
      'tunnel_outage',
      'climb_200m',
      'wideband_b1i_l1_e1',
      'wideband_dynamic_20m',
    ])
  })

  it('ships the 20.46M wideband dynamic preset with the shm guard', () => {
    const wide = scenarioById('wideband_dynamic_20m')
    expect(wide?.signal).toBe('Multi Wideband (BDS+GPS+GAL)')
    expect(wide?.fs).toBe(20_460_000)
    expect(wide?.gain).toBe(89.75)
    expect(wide?.route_hold_s).toBe(120)
    expect(wide?.min_shm_gb).toBe(13)
    expect(wide?.mode).toBe('route')
  })

  it('ships the Beijing Galileo E1 5M/12-sat template', () => {
    const gal = scenarioById('beijing_gal_e1')
    expect(gal?.point).toEqual({ lat: 39.9042, lon: 116.4074, alt: 50 })
    expect(gal?.signal).toBe('Galileo E1')
    expect(gal?.fs).toBe(5_000_000)
    expect(gal?.gal_max_sat).toBe(12)
    expect(gal?.route_hold_s).toBe(120)
    expect(gal?.mode).toBe('route')
  })

  it('carries the Tokyo QZSS and wideband RF parameters', () => {
    const tokyo = scenarioById('tokyo_qzss_multi')
    expect(tokyo?.point).toEqual({ lat: 35.6762, lon: 139.6503, alt: 40 })
    expect(tokyo?.signal).toBe('Multi L1 (GPS+GAL+QZSS)')
    expect(tokyo?.qzss_ignore_health).toBe(true)

    const wide = scenarioById('wideband_b1i_l1_e1')
    expect(wide?.signal).toBe('Multi Wideband (BDS+GPS+GAL)')
    expect(wide?.fs).toBe(20_460_000)
    expect(wide?.gain).toBe(89.75)
    expect(wide?.min_shm_gb).toBe(13)
  })

  it('fills climb and outage for the profile scenarios', () => {
    expect(scenarioById('climb_200m')?.climb_m).toBe(200)
    expect(scenarioById('tunnel_outage')?.outage).toBe('210:230')
    expect(scenarioById('highway_900s')?.duration_s).toBe(900)
    expect(scenarioById('highway_900s')?.speed_mps).toBe(25)
  })

  it('route scenarios have two waypoints and a static scenario does not', () => {
    for (const preset of SCENARIO_PRESETS) {
      if (preset.mode === 'route') {
        expect(preset.waypoints?.length).toBeGreaterThanOrEqual(2)
      } else {
        expect(preset.waypoints).toBeUndefined()
      }
    }
  })

  it('returns undefined for unknown ids', () => {
    expect(scenarioById('nope')).toBeUndefined()
  })
})
