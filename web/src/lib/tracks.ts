export type LatLonPoint = { lat: number; lon: number }

export type TrackBounds = {
  minLat: number
  maxLat: number
  minLon: number
  maxLon: number
  spanLat: number
  spanLon: number
}

/** SVG geometry of the compact sparkline; unchanged from the single-curve preview. */
export const SPARK = { width: 260, height: 100, padX: 10, padY: 10, viewH: 130 } as const

/**
 * One bounding box across every supplied track so overlaid receivers share a
 * single coordinate projection.  A 1e-6 floor keeps a static point drawable.
 */
export function unifiedBounds(tracks: ReadonlyArray<ReadonlyArray<LatLonPoint>>): TrackBounds | null {
  let minLat = Infinity
  let maxLat = -Infinity
  let minLon = Infinity
  let maxLon = -Infinity
  let seen = false
  for (const track of tracks) {
    for (const point of track) {
      if (!Number.isFinite(point.lat) || !Number.isFinite(point.lon)) continue
      seen = true
      if (point.lat < minLat) minLat = point.lat
      if (point.lat > maxLat) maxLat = point.lat
      if (point.lon < minLon) minLon = point.lon
      if (point.lon > maxLon) maxLon = point.lon
    }
  }
  if (!seen) return null
  return {
    minLat,
    maxLat,
    minLon,
    maxLon,
    spanLat: Math.max(maxLat - minLat, 1e-6),
    spanLon: Math.max(maxLon - minLon, 1e-6),
  }
}

export function projectPoint(point: LatLonPoint, bounds: TrackBounds): { x: number; y: number } {
  const x = SPARK.padX + ((point.lon - bounds.minLon) / bounds.spanLon) * SPARK.width
  const y = SPARK.viewH - SPARK.padY - ((point.lat - bounds.minLat) / bounds.spanLat) * SPARK.height
  return { x, y }
}

/** `x,y x,y …` polyline string under the shared bounds. */
export function projectTrack(points: ReadonlyArray<LatLonPoint>, bounds: TrackBounds): string {
  return points
    .filter((p) => Number.isFinite(p.lat) && Number.isFinite(p.lon))
    .map((p) => {
      const { x, y } = projectPoint(p, bounds)
      return `${x.toFixed(1)},${y.toFixed(1)}`
    })
    .join(' ')
}
