export type SpeedPoint = {
  t: number
  speed_mps: number
  phase?: string
  heading_deg?: number
}

export type ChartMargin = {
  top: number
  right: number
  bottom: number
  left: number
}

export type PlotRect = {
  x: number
  y: number
  width: number
  height: number
  right: number
  bottom: number
}

export type ChartPoint = {
  x: number
  y: number
  index: number
  t: number
  speed_mps: number
  point: SpeedPoint
}

export type AxisTick = {
  value: number
  pos: number
  label: string
}

export type SpeedChartGeometry = {
  width: number
  height: number
  plot: PlotRect
  xMin: number
  xMax: number
  yMin: number
  yMax: number
  xTicks: AxisTick[]
  yTicks: AxisTick[]
  points: ChartPoint[]
  linePath: string
  areaPath: string
}

export type TooltipRow = {
  label: string
  value: string
}

export type SpeedTooltip = {
  title: string
  kmh: number
  rows: TooltipRow[]
}

export const SPEED_CHART_HEIGHT = 300
export const SPEED_CHART_MARGIN: ChartMargin = { top: 32, right: 24, bottom: 38, left: 54 }

export function speedToKmh(speedMps: number): number {
  return speedMps * 3.6
}

export function computePlotRect(
  width: number,
  height: number,
  margin: ChartMargin = SPEED_CHART_MARGIN,
): PlotRect {
  const w = Math.max(0, width - margin.left - margin.right)
  const h = Math.max(0, height - margin.top - margin.bottom)
  return {
    x: margin.left,
    y: margin.top,
    width: w,
    height: h,
    right: margin.left + w,
    bottom: margin.top + h,
  }
}

function niceStep(span: number, count: number): number {
  const rough = span / Math.max(1, count)
  if (!(rough > 0) || !Number.isFinite(rough)) return 1
  const pow = Math.floor(Math.log10(rough))
  const base = Math.pow(10, pow)
  const norm = rough / base
  let factor = 10
  if (norm <= 1) factor = 1
  else if (norm <= 2) factor = 2
  else if (norm <= 2.5) factor = 2.5
  else if (norm <= 5) factor = 5
  return factor * base
}

/** Build human-friendly, evenly spaced tick values covering [min, max]. */
export function niceTicks(min: number, max: number, count = 5): number[] {
  let lo = Number.isFinite(min) ? min : 0
  let hi = Number.isFinite(max) ? max : 1
  if (hi < lo) [lo, hi] = [hi, lo]
  if (hi === lo) hi = lo + 1
  const step = niceStep(hi - lo, count)
  const start = Math.floor(lo / step) * step
  const end = Math.ceil(hi / step) * step
  const n = Math.round((end - start) / step)
  const ticks: number[] = []
  for (let i = 0; i <= n; i++) {
    const raw = start + i * step
    const value = Math.abs(raw) < step * 1e-9 ? 0 : Number(raw.toPrecision(12))
    ticks.push(value)
  }
  return ticks
}

export function linearScale(
  domainMin: number,
  domainMax: number,
  rangeMin: number,
  rangeMax: number,
): (value: number) => number {
  const span = domainMax - domainMin
  if (!Number.isFinite(span) || span === 0) return () => (rangeMin + rangeMax) / 2
  return (value: number) => rangeMin + ((value - domainMin) / span) * (rangeMax - rangeMin)
}

export function formatAxisNumber(value: number): string {
  if (!Number.isFinite(value)) return ''
  return Number.isInteger(value) ? String(value) : String(Number(value.toFixed(2)))
}

export function formatTimeTick(value: number): string {
  return Number.isFinite(value) ? value.toFixed(0) : ''
}

function roundCoord(value: number): number {
  return Number(value.toFixed(2))
}

export function buildLinePath(points: ReadonlyArray<{ x: number; y: number }>): string {
  if (!points.length) return ''
  return points
    .map((point, index) => `${index === 0 ? 'M' : 'L'}${point.x} ${point.y}`)
    .join(' ')
}

export function buildAreaPath(
  points: ReadonlyArray<{ x: number; y: number }>,
  baselineY: number,
): string {
  if (!points.length) return ''
  const first = points[0]
  const last = points[points.length - 1]
  const line = buildLinePath(points)
  return `${line} L${last.x} ${baselineY} L${first.x} ${baselineY} Z`
}

export function findNearestPointIndex(
  points: ReadonlyArray<{ x: number }>,
  targetX: number,
): number {
  if (!points.length || !Number.isFinite(targetX)) return -1
  let bestIndex = 0
  let bestDistance = Math.abs(points[0].x - targetX)
  for (let i = 1; i < points.length; i++) {
    const distance = Math.abs(points[i].x - targetX)
    if (distance < bestDistance) {
      bestDistance = distance
      bestIndex = i
    }
  }
  return bestIndex
}

export function buildSpeedChartGeometry(
  data: SpeedPoint[],
  width = 640,
  height = SPEED_CHART_HEIGHT,
): SpeedChartGeometry {
  const safeWidth = Number.isFinite(width) && width > 0 ? width : 640
  const safeHeight = Number.isFinite(height) && height > 0 ? height : SPEED_CHART_HEIGHT
  const plot = computePlotRect(safeWidth, safeHeight)

  const valid: Array<{ point: SpeedPoint; index: number }> = []
  for (let index = 0; index < data.length; index++) {
    const point = data[index]
    if (Number.isFinite(point.t) && Number.isFinite(point.speed_mps)) {
      valid.push({ point, index })
    }
  }

  let rawXMin = 0
  let rawXMax = 4
  let rawYMin = 0
  let rawYMax = 1
  if (valid.length) {
    let minT = Infinity
    let maxT = -Infinity
    let minS = Infinity
    let maxS = -Infinity
    for (const { point } of valid) {
      if (point.t < minT) minT = point.t
      if (point.t > maxT) maxT = point.t
      if (point.speed_mps < minS) minS = point.speed_mps
      if (point.speed_mps > maxS) maxS = point.speed_mps
    }
    if (minT === maxT) {
      minT -= 1
      maxT += 1
    }
    rawXMin = minT
    rawXMax = maxT
    rawYMin = minS >= 0 ? 0 : minS
    rawYMax = maxS
  }

  const xTickValues = niceTicks(rawXMin, rawXMax, 5)
  const yTickValues = niceTicks(rawYMin, rawYMax, 4)
  const xMin = xTickValues[0]
  const xMax = xTickValues[xTickValues.length - 1]
  const yMin = yTickValues[0]
  const yMax = yTickValues[yTickValues.length - 1]

  const xScale = linearScale(xMin, xMax, plot.x, plot.right)
  const yScale = linearScale(yMin, yMax, plot.bottom, plot.y)

  const xTicks: AxisTick[] = xTickValues.map((value) => ({
    value,
    pos: roundCoord(xScale(value)),
    label: formatTimeTick(value),
  }))
  const yTicks: AxisTick[] = yTickValues.map((value) => ({
    value,
    pos: roundCoord(yScale(value)),
    label: formatAxisNumber(value),
  }))

  const points: ChartPoint[] = valid.map(({ point, index }) => {
    const roundedSpeed = Number(point.speed_mps.toFixed(3))
    return {
      x: roundCoord(xScale(point.t)),
      y: roundCoord(yScale(roundedSpeed)),
      index,
      t: point.t,
      speed_mps: roundedSpeed,
      point,
    }
  })

  return {
    width: safeWidth,
    height: safeHeight,
    plot,
    xMin,
    xMax,
    yMin,
    yMax,
    xTicks,
    yTicks,
    points,
    linePath: buildLinePath(points),
    areaPath: buildAreaPath(points, plot.bottom),
  }
}

export function formatSpeedTooltip(point: SpeedPoint): SpeedTooltip {
  const kmh = speedToKmh(point.speed_mps)
  const rows: TooltipRow[] = [
    {
      label: '速度',
      value: `${point.speed_mps.toFixed(2)} m/s (${kmh.toFixed(1)} km/h)`,
    },
  ]
  if (point.phase) {
    rows.push({ label: '阶段', value: point.phase })
  }
  if (typeof point.heading_deg === 'number' && Number.isFinite(point.heading_deg)) {
    rows.push({ label: '航向', value: `${point.heading_deg.toFixed(1)}°` })
  }
  return {
    title: `t = ${point.t.toFixed(1)} s`,
    kmh,
    rows,
  }
}
