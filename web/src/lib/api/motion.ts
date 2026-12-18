import { json } from './client'

export type RouteItem = {
  id: string
  name?: string
  geometry: { type: 'LineString'; coordinates: [number, number][] }
  distance_m: number
  duration_s: number
  waypoints?: { lat: number; lon: number }[]
  segments?: Array<{
    geometry: { type: 'LineString'; coordinates: [number, number][] }
    distance_m?: number
    duration_s?: number
    speed_mps?: number
    stop_s?: number
  }>
}

export async function getRoutes(): Promise<RouteItem[]> {
  const r = await json<{ routes: RouteItem[] }>(await fetch('/api/v1/routes'))
  return r.routes
}

export type MotionPreset = {
  id: string
  name: string
  target_speed_mps: number
  accel_mps2: number
  decel_mps2: number
  max_lat_accel: number
  max_yaw_rate_dps: number
}

export async function getMotionPresets(): Promise<MotionPreset[]> {
  const r = await json<{ presets: MotionPreset[] }>(await fetch('/api/v1/motion/presets'))
  return r.presets
}

export type TrajectoryRequest = {
  geometry: { type: 'LineString'; coordinates: [number, number][] }
  segments?: Array<{
    geometry: { type: 'LineString'; coordinates: [number, number][] }
    speed_mps?: number
    accel_mps2?: number
    decel_mps2?: number
    stop_s?: number
  }>
  profile: Record<string, unknown>
  altitude_m?: number
  climb_m?: number
  rate_hz?: number
}

export type TrajectoryResponse = {
  points: Array<{
    t: number
    lat: number
    lon: number
    alt: number
    speed_mps: number
    heading_deg: number
    phase: string
  }>
  distance_m: number
  duration_s: number
  warnings?: string[]
}

export type TrajectoryMeta = {
  id: string
  path: string
  points: number
  distance_m: number
  duration_s: number
  warnings?: string[]
  created_at: string
}

export async function saveTrajectory(req: TrajectoryRequest): Promise<TrajectoryMeta> {
  return json(
    await fetch('/api/v1/trajectories', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
    }),
  )
}

export async function getTrajectories(): Promise<TrajectoryMeta[]> {
  const r = await json<{ items: TrajectoryMeta[] }>(await fetch('/api/v1/trajectories'))
  return r.items
}

export async function previewMotion(req: TrajectoryRequest): Promise<TrajectoryResponse> {
  return json(
    await fetch('/api/v1/motion/preview', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(req),
    }),
  )
}

export type TimeScale = {
  week: number
  week_mod: number
  tow: number
  datetime: string
}

export type TimeScales = {
  utc: string
  leap_seconds: number
  gps: TimeScale
  galileo: TimeScale
  bds: TimeScale
}

export async function getTimeScales(utc?: string): Promise<TimeScales> {
  const q = utc ? `?utc=${encodeURIComponent(utc)}` : ''
  return json(await fetch(`/api/v1/time/scales${q}`, { cache: 'no-store' }))
}
