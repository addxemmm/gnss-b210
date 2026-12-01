import { describe, expect, it } from 'vitest'
import {
  RF_LINK_MODE_STORAGE_KEY,
  isRfLinkMode,
  linkGainFor,
  linkGainMismatch,
  readRfLinkMode,
  writeRfLinkMode,
} from '../linkMode'

function memoryStorage(initial: Record<string, string> = {}) {
  const store = { ...initial }
  return {
    getItem: (k: string) => store[k] ?? null,
    setItem: (k: string, v: string) => {
      store[k] = v
    },
    dump: () => store,
  }
}

describe('rf link mode', () => {
  it('defaults to the safe near-field chain', () => {
    expect(readRfLinkMode(memoryStorage())).toBe('near_field')
    expect(readRfLinkMode(null)).toBe('near_field')
  })

  it('persists the operator choice', () => {
    const storage = memoryStorage()
    writeRfLinkMode('shield_box', storage)
    expect(storage.dump()[RF_LINK_MODE_STORAGE_KEY]).toBe('shield_box')
    expect(readRfLinkMode(storage)).toBe('shield_box')
  })

  it('resolves gains per link mode and keeps the B1I long-run value', () => {
    expect(linkGainFor('near_field', 'GPS L1 C/A')).toBe(45)
    expect(linkGainFor('shield_box', 'GPS L1 C/A')).toBe(85)
    expect(linkGainFor('shield_box', 'BeiDou B1I')).toBe(89.75)
    expect(linkGainFor('near_field', 'BeiDou B1I')).toBe(45)
  })

  it('flags a profile gain that contradicts the selected chain', () => {
    expect(linkGainMismatch('shield_box', 'GPS L1 C/A', 45)).toBe(true)
    expect(linkGainMismatch('shield_box', 'GPS L1 C/A', 85)).toBe(false)
    expect(linkGainMismatch('near_field', 'GPS L1 C/A', 45)).toBe(false)
  })

  it('validates persisted values', () => {
    expect(isRfLinkMode('shield_box')).toBe(true)
    expect(isRfLinkMode('hack')).toBe(false)
    expect(readRfLinkMode(memoryStorage({ [RF_LINK_MODE_STORAGE_KEY]: 'hack' }))).toBe('near_field')
  })
})
