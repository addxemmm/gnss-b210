import { describe, expect, it } from 'vitest'
import {
  SPEED_CHART_HEIGHT,
  SPEED_CHART_MARGIN,
  buildAreaPath,
  buildLinePath,
  buildSpeedChartGeometry,
  computePlotRect,
  findNearestPointIndex,
  formatAxisNumber,
  formatSpeedTooltip,
  formatTimeTick,
  linearScale,
  niceTicks,
  speedToKmh,
  type SpeedPoint,
} from '../speedChart'

const SAMPLE: SpeedPoint[] = [
  { t: 0, speed_mps: 0, phase: 'idle' },
  { t: 2, speed_mps: 5 },
  { t: 4, speed_mps: 10, phase: 'cruise' },
]

describe('speedChart formatting', () => {
  it('converts m/s to km/h', () => {
    expect(speedToKmh(0)).toBe(0)
    expect(speedToKmh(10)).toBeCloseTo(36, 10)
    expect(speedToKmh(27.7778)).toBeCloseTo(100.00008, 5)
  })

  it('formats tooltip title and rows with optional fields', () => {
    const tip = formatSpeedTooltip({
      t: 12.34,
      speed_mps: 10,
      phase: 'cruise',
      heading_deg: 135.44,
    })
    expect(tip.title).toBe('t = 12.3 s')
    expect(tip.kmh).toBeCloseTo(36, 10)
    expect(tip.rows).toEqual([
      { label: '速度', value: '10.00 m/s (36.0 km/h)' },
      { label: '阶段', value: 'cruise' },
      { label: '航向', value: '135.4°' },
    ])
  })

  it('omits missing, empty or non-finite optional tooltip rows', () => {
    const minimal = formatSpeedTooltip({ t: 0, speed_mps: 1.234 })
    expect(minimal.rows).toEqual([{ label: '速度', value: '1.23 m/s (4.4 km/h)' }])

    const badHeading = formatSpeedTooltip({
      t: 1,
      speed_mps: 0,
      phase: '',
      heading_deg: Number.NaN,
    })
    expect(badHeading.rows).toHaveLength(1)
    expect(badHeading.rows[0].label).toBe('速度')
  })

  it('formats axis and time tick labels', () => {
    expect(formatAxisNumber(0)).toBe('0')
    expect(formatAxisNumber(-4)).toBe('-4')
    expect(formatAxisNumber(2.5)).toBe('2.5')
    expect(formatAxisNumber(12.345)).toBe('12.35')
    expect(formatAxisNumber(Number.NaN)).toBe('')
    expect(formatAxisNumber(Number.POSITIVE_INFINITY)).toBe('')

    expect(formatTimeTick(0)).toBe('0')
    expect(formatTimeTick(5)).toBe('5')
    expect(formatTimeTick(12.7)).toBe('13')
    expect(formatTimeTick(Number.NaN)).toBe('')
  })
})

describe('speedChart geometry', () => {
  it('computes plot rect from margins and clamps tiny sizes', () => {
    expect(computePlotRect(800, 300)).toEqual({
      x: 54,
      y: 32,
      width: 722,
      height: 230,
      right: 776,
      bottom: 262,
    })
    expect(SPEED_CHART_MARGIN).toEqual({ top: 32, right: 24, bottom: 38, left: 54 })

    const tinyWidth = computePlotRect(40, 300)
    expect(tinyWidth.width).toBe(0)
    expect(tinyWidth.right).toBe(54)
    expect(tinyWidth.bottom).toBe(262)

    const tinyHeight = computePlotRect(800, 30)
    expect(tinyHeight.height).toBe(0)
    expect(tinyHeight.bottom).toBe(32)
  })

  it('builds ascending nice ticks for typical, zero-span, reversed and negative domains', () => {
    expect(niceTicks(0, 15.2, 4)).toEqual([0, 5, 10, 15, 20])
    expect(niceTicks(0, 100, 5)).toEqual([0, 20, 40, 60, 80, 100])

    const flat = niceTicks(5, 5, 4)
    expect(flat.length).toBeGreaterThan(1)
    expect(flat[0]).toBe(5)
    expect(flat[flat.length - 1]).toBe(6)

    const reversed = niceTicks(20, 0, 4)
    expect(reversed).toEqual([0, 5, 10, 15, 20])
    for (let i = 1; i < reversed.length; i++) {
      expect(reversed[i]).toBeGreaterThan(reversed[i - 1])
    }

    const negative = niceTicks(-3, 3, 4)
    expect(negative[0]).toBeLessThanOrEqual(-3)
    expect(negative[negative.length - 1]).toBeGreaterThanOrEqual(3)

    const fallback = niceTicks(Number.NaN, Number.NaN)
    expect(fallback.length).toBeGreaterThan(1)
    expect(fallback.every((v) => Number.isFinite(v))).toBe(true)
  })

  it('scales linearly and handles zero-span domains', () => {
    const scale = linearScale(0, 10, 100, 200)
    expect(scale(0)).toBe(100)
    expect(scale(5)).toBe(150)
    expect(scale(10)).toBe(200)

    const flat = linearScale(5, 5, 0, 10)
    expect(flat(42)).toBe(5)
  })

  it('builds line and area SVG paths', () => {
    const pts = [
      { x: 1, y: 2 },
      { x: 3, y: 4 },
    ]
    expect(buildLinePath([])).toBe('')
    expect(buildLinePath(pts)).toBe('M1 2 L3 4')
    expect(buildAreaPath([], 10)).toBe('')
    expect(buildAreaPath(pts, 10)).toBe('M1 2 L3 4 L3 10 L1 10 Z')
  })

  it('finds the nearest point index and clamps ends', () => {
    const pts = [{ x: 10 }, { x: 20 }, { x: 30 }]
    expect(findNearestPointIndex([], 12)).toBe(-1)
    expect(findNearestPointIndex(pts, Number.NaN)).toBe(-1)
    expect(findNearestPointIndex(pts, -100)).toBe(0)
    expect(findNearestPointIndex(pts, 10)).toBe(0)
    expect(findNearestPointIndex(pts, 14)).toBe(0)
    expect(findNearestPointIndex(pts, 15)).toBe(0)
    expect(findNearestPointIndex(pts, 15.1)).toBe(1)
    expect(findNearestPointIndex(pts, 25)).toBe(1)
    expect(findNearestPointIndex(pts, 500)).toBe(2)
  })

  it('builds full geometry with ticks, scaled points and paths', () => {
    const geometry = buildSpeedChartGeometry(SAMPLE, 800, 300)
    expect(geometry.width).toBe(800)
    expect(geometry.height).toBe(300)
    expect(geometry.plot).toEqual(computePlotRect(800, 300))
    expect(geometry.xMin).toBe(0)
    expect(geometry.xMax).toBe(4)
    expect(geometry.yMin).toBe(0)
    expect(geometry.yMax).toBe(10)

    expect(geometry.xTicks.map((tick) => tick.label)).toEqual(['0', '1', '2', '3', '4'])
    expect(geometry.yTicks.map((tick) => tick.label)).toEqual(['0', '2.5', '5', '7.5', '10'])
    for (const tick of geometry.xTicks) {
      expect(tick.pos).toBeGreaterThanOrEqual(geometry.plot.x)
      expect(tick.pos).toBeLessThanOrEqual(geometry.plot.right)
    }
    for (const tick of geometry.yTicks) {
      expect(tick.pos).toBeGreaterThanOrEqual(geometry.plot.y)
      expect(tick.pos).toBeLessThanOrEqual(geometry.plot.bottom)
    }

    expect(geometry.points).toHaveLength(3)
    expect(geometry.points[0]).toMatchObject({ x: 54, y: 262, index: 0, speed_mps: 0 })
    expect(geometry.points[1]).toMatchObject({ x: 415, y: 147, index: 1, speed_mps: 5 })
    expect(geometry.points[2]).toMatchObject({ x: 776, y: 32, index: 2, speed_mps: 10 })
    expect(geometry.linePath).toBe('M54 262 L415 147 L776 32')
    expect(geometry.areaPath).toBe('M54 262 L415 147 L776 32 L776 262 L54 262 Z')
  })

  it('handles empty, single-point, constant and non-finite data', () => {
    const empty = buildSpeedChartGeometry([], 800, 300)
    expect(empty.width).toBe(800)
    expect(empty.height).toBe(SPEED_CHART_HEIGHT)
    expect(empty.points).toEqual([])
    expect(empty.linePath).toBe('')
    expect(empty.areaPath).toBe('')
    expect(empty.xTicks.length).toBeGreaterThan(1)
    expect(empty.yTicks.length).toBeGreaterThan(1)
    expect(empty.xTicks.every((tick) => Number.isFinite(tick.pos))).toBe(true)

    const single = buildSpeedChartGeometry([{ t: 10, speed_mps: 3 }], 800, 300)
    expect(single.xMin).toBeLessThan(10)
    expect(single.xMax).toBeGreaterThan(10)
    expect(single.points).toHaveLength(1)
    expect(single.points[0].x).toBe(415)

    const constant = buildSpeedChartGeometry(
      [
        { t: 0, speed_mps: 0 },
        { t: 1, speed_mps: 0 },
      ],
      800,
      300,
    )
    expect(constant.yMin).toBe(0)
    expect(constant.yMax).toBeGreaterThan(0)
    expect(constant.points.every((pt) => pt.y === constant.plot.bottom)).toBe(true)

    const filtered = buildSpeedChartGeometry(
      [
        { t: 0, speed_mps: Number.NaN },
        { t: 1, speed_mps: 4 },
      ],
      800,
      300,
    )
    expect(filtered.points).toHaveLength(1)
    expect(filtered.points[0].index).toBe(1)
    expect(filtered.points[0].speed_mps).toBe(4)

    const fallback = buildSpeedChartGeometry(SAMPLE, 0, 0)
    expect(fallback.width).toBe(640)
    expect(fallback.height).toBe(SPEED_CHART_HEIGHT)
  })
})
