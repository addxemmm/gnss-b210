export type Waypoint = { lat: number; lon: number; alt?: number }

const R = 6_371_000

export function haversine(a: Waypoint, b: Waypoint): number {
  const dLat = ((b.lat - a.lat) * Math.PI) / 180
  const dLon = ((b.lon - a.lon) * Math.PI) / 180
  const la1 = (a.lat * Math.PI) / 180
  const la2 = (b.lat * Math.PI) / 180
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(la1) * Math.cos(la2) * Math.sin(dLon / 2) ** 2
  return 2 * R * Math.asin(Math.sqrt(h))
}

export function lineDistance(points: [number, number][]): number {
  let d = 0
  for (let i = 1; i < points.length; i++) {
    d += haversine(
      { lat: points[i - 1][1], lon: points[i - 1][0] },
      { lat: points[i][1], lon: points[i][0] },
    )
  }
  return d
}

export function straightGeometry(points: Waypoint[]): {
  type: 'LineString'
  coordinates: [number, number][]
} {
  return {
    type: 'LineString',
    coordinates: points.map((p) => [p.lon, p.lat] as [number, number]),
  }
}

export function routeModeForPreset(preset: string): 'driving' | 'walking' | 'cycling' {
  if (preset === 'walking') return 'walking'
  if (preset === 'cycling' || preset === 'ebike') return 'cycling'
  return 'driving'
}

/**
 * Locate a time on a sampled trajectory: returns the surrounding samples and
 * the 0..1 ratio, clamped to the ends. Used for the live map cursor.
 */
export function sampleTrack<T extends { t: number }>(
  track: T[],
  time: number,
): { from: T; to: T; ratio: number } | null {
  if (track.length === 0) return null
  if (track.length === 1) return { from: track[0], to: track[0], ratio: 0 }
  const first = track[0]
  const last = track[track.length - 1]
  if (time <= first.t) return { from: first, to: first, ratio: 0 }
  if (time >= last.t) return { from: last, to: last, ratio: 0 }
  let lo = 0
  let hi = track.length - 1
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1
    if (track[mid].t <= time) lo = mid
    else hi = mid
  }
  const from = track[lo]
  const to = track[hi]
  const span = to.t - from.t
  return { from, to, ratio: span > 0 ? (time - from.t) / span : 0 }
}
