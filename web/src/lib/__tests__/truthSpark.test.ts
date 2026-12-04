import { describe, expect, it } from 'vitest'
import { projectPoint, projectTrack, unifiedBounds } from '../tracks'

describe('unifiedBounds', () => {
  it('spans truth + UB482 + phone tracks in one box', () => {
    const bounds = unifiedBounds([
      [
        { lat: 0, lon: 0 },
        { lat: 1, lon: 1 },
      ],
      [{ lat: -1, lon: 2 }],
      [
        { lat: 0.5, lon: 0.25 },
        { lat: 0.75, lon: 1.5 },
      ],
    ])
    expect(bounds).toEqual({
      minLat: -1,
      maxLat: 1,
      minLon: 0,
      maxLon: 2,
      spanLat: 2,
      spanLon: 2,
    })
  })

  it('ignores empty tracks and non-finite points', () => {
    expect(unifiedBounds([])).toBeNull()
    expect(unifiedBounds([[], [{ lat: Number.NaN, lon: 1 }]])).toBeNull()
    expect(unifiedBounds([[{ lat: 3, lon: 4 }]])).toEqual({
      minLat: 3,
      maxLat: 3,
      minLon: 4,
      maxLon: 4,
      spanLat: 1e-6,
      spanLon: 1e-6,
    })
  })
})

describe('shared projection', () => {
  const bounds = unifiedBounds([
    [
      { lat: 0, lon: 0 },
      { lat: 1, lon: 1 },
    ],
    [{ lat: -1, lon: 2 }],
  ])!

  it('maps the union corners to the SVG extents', () => {
    // North-west corner of the union box: min lon, max lat.
    expect(projectPoint({ lat: 1, lon: 0 }, bounds)).toEqual({ x: 10, y: 20 })
    // South-east corner: max lon, min lat.
    expect(projectPoint({ lat: -1, lon: 2 }, bounds)).toEqual({ x: 270, y: 120 })
  })

  it('keeps every track inside the same frame', () => {
    const tracks = [
      [
        { lat: 0, lon: 0 },
        { lat: 1, lon: 1 },
      ],
      [
        { lat: -1, lon: 2 },
        { lat: 0, lon: 1.5 },
      ],
    ]
    for (const track of tracks) {
      for (const point of track) {
        const { x, y } = projectPoint(point, bounds)
        expect(x).toBeGreaterThanOrEqual(10)
        expect(x).toBeLessThanOrEqual(270)
        expect(y).toBeGreaterThanOrEqual(20)
        expect(y).toBeLessThanOrEqual(120)
      }
    }
  })

  it('matches the legacy single-curve geometry when only truth exists', () => {
    // Two corners of a 0.001° box: legacy code maps them to (10,20) and (270,120).
    const truth = [
      { lat: 0, lon: 0 },
      { lat: 0.001, lon: 0.001 },
    ]
    const only = unifiedBounds([truth])!
    expect(projectTrack(truth, only)).toBe('10.0,120.0 270.0,20.0')
  })

  it('uses the union box, not the truth-only box, when tracks are overlaid', () => {
    const truthOnly = unifiedBounds([[{ lat: 0, lon: 0 }]])!
    expect(projectPoint({ lat: 0, lon: 0 }, truthOnly)).toEqual({ x: 10, y: 120 })
    expect(projectPoint({ lat: 0, lon: 0 }, bounds)).toEqual({ x: 10, y: 70 })
  })
})
