import { describe, expect, it } from 'vitest'
import { haversine, lineDistance, routeModeForPreset, sampleTrack, straightGeometry } from '../geo'

const track = [
  { t: 0, lat: 0, lon: 0, speed_mps: 0 },
  { t: 10, lat: 0, lon: 0.001, speed_mps: 10 },
  { t: 20, lat: 0.001, lon: 0.001, speed_mps: 5 },
]

describe('geo helpers', () => {
  it('computes haversine and polyline distance in metres', () => {
    expect(haversine({ lat: 0, lon: 0 }, { lat: 0, lon: 1 })).toBeCloseTo(111_195, -2)
    expect(
      lineDistance([
        [0, 0],
        [0.001, 0],
        [0.001, 0.001],
      ]),
    ).toBeGreaterThan(200)
  })

  it('builds a GeoJSON LineString from waypoints', () => {
    expect(straightGeometry([{ lat: 1, lon: 2 }, { lat: 3, lon: 4 }])).toEqual({
      type: 'LineString',
      coordinates: [
        [2, 1],
        [4, 3],
      ],
    })
  })

  it('maps motion presets to OSRM profiles', () => {
    expect(routeModeForPreset('walking')).toBe('walking')
    expect(routeModeForPreset('cycling')).toBe('cycling')
    expect(routeModeForPreset('ebike')).toBe('cycling')
    expect(routeModeForPreset('car_highway')).toBe('driving')
  })
})

describe('sampleTrack', () => {
  it('clamps before and after the track', () => {
    const before = sampleTrack(track, -5)
    expect(before?.from).toBe(track[0])
    expect(before?.ratio).toBe(0)
    const after = sampleTrack(track, 99)
    expect(after?.from).toBe(track[2])
  })

  it('interpolates the middle of a segment', () => {
    const sample = sampleTrack(track, 15)
    expect(sample?.from).toBe(track[1])
    expect(sample?.to).toBe(track[2])
    expect(sample?.ratio).toBeCloseTo(0.5)
  })

  it('handles empty and single-point tracks', () => {
    expect(sampleTrack([], 3)).toBeNull()
    expect(sampleTrack([track[0]], 3)?.ratio).toBe(0)
  })
})
