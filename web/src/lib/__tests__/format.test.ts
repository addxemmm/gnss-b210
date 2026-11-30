import { describe, expect, it } from 'vitest'
import { fromWgs84, gcj02ToWgs84, toWgs84, wgs84ToGcj02 } from '../coords'
import {
  CONSTELLATION_META,
  JOB_STATE_META,
  QUICK_STATE_META,
  SIGNAL_SYSTEM_LABEL,
  SIGNAL_SYSTEM_ORDER,
  fmtOffset,
  fmtOffsetLabel,
  fmtRateMsps,
  fmtTow,
  fmtUtc,
  formatBytes,
  formatTime,
  isoFromLocal,
  toLocalInput,
} from '../format'

describe('format utilities', () => {
  it('formats byte counts cleanly', () => {
    expect(formatBytes(undefined)).toBe('0 B')
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(-10)).toBe('0 B')
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(1024)).toBe('1.0 KB')
    expect(formatBytes(1536)).toBe('1.5 KB')
    expect(formatBytes(150 * 1024)).toBe('150 KB')
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe('2.5 GB')
  })

  it('formats sample rates in Msps', () => {
    expect(fmtRateMsps(0)).toBe('0 Msps')
    expect(fmtRateMsps(2_500_000)).toBe('2.5 Msps')
    expect(fmtRateMsps(20_460_000)).toBe('20.46 Msps')
    expect(fmtRateMsps(10_000_000)).toBe('10 Msps')
  })

  it('roundtrips toLocalInput and isoFromLocal with timezone offset', () => {
    const iso = '2026-06-15T08:30:45.000Z'
    const localBjt = toLocalInput(iso, 480)
    expect(localBjt).toBe('2026-06-15T16:30:45')
    expect(isoFromLocal(localBjt, 480)).toBe(iso)

    const localNeg = toLocalInput(iso, -300)
    expect(localNeg).toBe('2026-06-15T03:30:45')
    expect(isoFromLocal(localNeg, -300)).toBe(iso)

    expect(isoFromLocal('')).toBe('')
    expect(isoFromLocal('not-a-date')).toBe('')
    expect(toLocalInput('invalid')).toBe('')
  })

  it('formats UTC offset labels and timestamps', () => {
    expect(fmtOffsetLabel(480)).toBe('UTC+8')
    expect(fmtOffsetLabel(0)).toBe('UTC+0')
    expect(fmtOffsetLabel(-300)).toBe('UTC-5')
    expect(fmtOffsetLabel(330)).toBe('UTC+5:30')

    const iso = '2026-06-15T08:30:45.000Z'
    expect(fmtUtc(iso)).toBe('2026-06-15 08:30:45 UTC')
    expect(fmtUtc(null)).toBe('—')
    expect(fmtOffset(iso, 480)).toBe('2026-06-15 16:30:45')
    expect(formatTime(iso, 480)).toBe('2026-06-15 16:30:45')
    expect(formatTime(undefined)).toBe('—')
    expect(fmtTow(123.456)).toBe('123.5 s')
  })

  it('exports complete domain metadata maps', () => {
    expect(SIGNAL_SYSTEM_ORDER).toEqual([
      'GPS',
      'Galileo',
      'BeiDou',
      'GLONASS',
      'QZSS',
      'Multi',
      'NavIC',
      'SBAS',
    ])
    for (const sys of SIGNAL_SYSTEM_ORDER) {
      expect(CONSTELLATION_META[sys]).toBeDefined()
      expect(SIGNAL_SYSTEM_LABEL[sys]).toBeDefined()
    }
    expect(JOB_STATE_META.running.color).toBe('processing')
    expect(QUICK_STATE_META.transmitting.text).toBe('正在发射')
  })
})

describe('coordinate transforms', () => {
  it('roundtrips wgs84ToGcj02 and gcj02ToWgs84 inside China with sub-meter accuracy', () => {
    const beijing = { lat: 39.908722, lon: 116.397499 }
    const gcj = wgs84ToGcj02(beijing.lat, beijing.lon)
    expect(Math.abs(gcj.lat - beijing.lat)).toBeGreaterThan(0.0005)
    expect(Math.abs(gcj.lon - beijing.lon)).toBeGreaterThan(0.0005)

    const back = gcj02ToWgs84(gcj.lat, gcj.lon)
    expect(back.lat).toBeCloseTo(beijing.lat, 6)
    expect(back.lon).toBeCloseTo(beijing.lon, 6)
  })

  it('leaves coordinates outside China unchanged', () => {
    const nairobi = { lat: -1.2864, lon: 36.8172 }
    expect(wgs84ToGcj02(nairobi.lat, nairobi.lon)).toEqual(nairobi)
    expect(gcj02ToWgs84(nairobi.lat, nairobi.lon)).toEqual(nairobi)
  })

  it('roundtrips fromWgs84 and toWgs84 for BD09', () => {
    const shanghai = { lat: 31.2304, lon: 121.4737 }
    const bd = fromWgs84(shanghai.lat, shanghai.lon, 'BD09')
    const back = toWgs84(bd.lat, bd.lon, 'BD09')
    expect(back.lat).toBeCloseTo(shanghai.lat, 5)
    expect(back.lon).toBeCloseTo(shanghai.lon, 5)
  })
})
