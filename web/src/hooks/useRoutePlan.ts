import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { message } from 'antd'
import {
  getRoutes,
  previewMotion,
  type RouteItem,
} from '../lib/api'
import {
  haversine,
  lineDistance,
  routeModeForPreset,
  straightGeometry,
  type Waypoint,
} from '../lib/geo'
import { useAppStore } from '../store/appStore'
import type { QueueSegment, RoutePlan } from '../components/console/ConsoleMap'

export const DEFAULT_POINT = { lat: -1.2864, lon: 36.8172, alt: 1795 } // Nairobi

export type MotionTrackPoint = {
  t: number
  lat: number
  lon: number
  alt: number
  speed_mps: number
}

/**
 * Route/waypoint/queue state plus the motion preview used for the duration
 * summary and the live map cursor.
 */
export function useRoutePlan({ setRoutes }: { setRoutes: (routes: RouteItem[]) => void }) {
  const staticPoint = useAppStore((s) => s.staticPoint)
  const setStaticPoint = useAppStore((s) => s.setStaticPoint)

  const point = staticPoint ?? DEFAULT_POINT
  const [preset, setPreset] = useState('car_city')
  const [motionSpeed, setMotionSpeed] = useState<number | null>(null)
  const [motionAccel, setMotionAccel] = useState<number | null>(null)
  const [motionDecel, setMotionDecel] = useState<number | null>(null)
  const [stopAtEnd, setStopAtEnd] = useState<number | null>(null)
  const [climbM, setClimbM] = useState<number | null>(null)

  const [waypoints, setWaypoints] = useState<Waypoint[]>([])
  const [plan, setPlan] = useState<RoutePlan | null>(null)
  const [queue, setQueue] = useState<QueueSegment[]>([])
  const [planning, setPlanning] = useState(false)
  const [routeDuration, setRouteDuration] = useState<number | null>(null)
  const [motionTrack, setMotionTrack] = useState<MotionTrackPoint[]>([])

  const [saveQueueOpen, setSaveQueueOpen] = useState(false)
  const [loadRouteOpen, setLoadRouteOpen] = useState(false)
  const [queueName, setQueueName] = useState('')

  const planSeq = useRef(0)

  const currentSegment = useMemo<QueueSegment | null>(() => {
    if (plan) {
      const coords = plan.geometry.coordinates
      if (coords.length < 2) return null
      return {
        id: 'current',
        geometry: plan.geometry,
        distance_m: plan.distance_m,
        duration_s: plan.duration_s,
        start: { lat: coords[0][1], lon: coords[0][0] },
        end: { lat: coords[coords.length - 1][1], lon: coords[coords.length - 1][0] },
      }
    }
    if (waypoints.length >= 2) {
      const geometry = straightGeometry(waypoints)
      return {
        id: 'current',
        geometry,
        distance_m: lineDistance(geometry.coordinates),
        duration_s: 0,
        start: waypoints[0],
        end: waypoints[waypoints.length - 1],
      }
    }
    return null
  }, [plan, waypoints])

  const segments = useMemo(
    () => (currentSegment ? [...queue, currentSegment] : queue),
    [queue, currentSegment],
  )

  const combinedCoords = useMemo(() => {
    const out: [number, number][] = []
    for (const seg of segments) {
      for (const coord of seg.geometry.coordinates) {
        const last = out[out.length - 1]
        if (!last || last[0] !== coord[0] || last[1] !== coord[1]) out.push(coord)
      }
    }
    return out
  }, [segments])

  const combinedGeometry = useMemo(
    () => ({ type: 'LineString' as const, coordinates: combinedCoords }),
    [combinedCoords],
  )
  const combinedDistance = useMemo(() => lineDistance(combinedCoords), [combinedCoords])
  const hasRoute = combinedCoords.length >= 2

  const motionProfile = useMemo(() => {
    const p: Record<string, unknown> = { preset }
    if (motionSpeed != null) p.target_speed_mps = motionSpeed
    if (motionAccel != null) p.accel_mps2 = motionAccel
    if (motionDecel != null) p.decel_mps2 = motionDecel
    if (stopAtEnd != null) p.stop_at_end_s = stopAtEnd
    return p
  }, [preset, motionSpeed, motionAccel, motionDecel, stopAtEnd])

  const segmentPayload = useMemo(
    () =>
      segments.map((s) => ({
        geometry: s.geometry,
        speed_mps: s.speed_mps,
        stop_s: s.stop_s,
      })),
    [segments],
  )

  useEffect(() => {
    if (!hasRoute) {
      setRouteDuration(null)
      setMotionTrack([])
      return
    }    let cancelled = false
    previewMotion({
      geometry: combinedGeometry,
      segments: segmentPayload,
      profile: motionProfile,
      altitude_m: point.alt,
      climb_m: climbM ?? undefined,
      rate_hz: 2,
    })
      .then((r) => {
        if (cancelled) return
        setRouteDuration(r.duration_s > 0 ? r.duration_s : null)
        setMotionTrack(
          r.points.map((p) => ({
            t: p.t,
            lat: p.lat,
            lon: p.lon,
            alt: p.alt,
            speed_mps: p.speed_mps,
          })),
        )
      })
      .catch(() => {
        if (cancelled) return
        setRouteDuration(null)
        setMotionTrack([])
      })
    return () => {
      cancelled = true
    }
  }, [combinedGeometry, segmentPayload, hasRoute, motionProfile, point.alt, climbM])

  const planRoute = useCallback(
    async (pts: Waypoint[]) => {
      if (pts.length < 2) {
        setPlan(null)
        return
      }
      const seq = ++planSeq.current
      setPlanning(true)
      try {
        const r = await fetch('/api/v1/routes/plan', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            mode: routeModeForPreset(preset),
            provider: 'osrm',
            waypoints: pts,
          }),
        })
        if (!r.ok) throw new Error(await r.text())
        const data = (await r.json()) as RoutePlan
        if (seq === planSeq.current) {
          setPlan(data)
          if (data.warning) message.warning(data.warning)
        }
      } catch {
        if (seq !== planSeq.current) return
        const distance = pts.slice(1).reduce((acc, p, i) => acc + haversine(pts[i], p), 0)
        setPlan({
          geometry: straightGeometry(pts),
          distance_m: distance,
          duration_s: 0,
          provider: 'straight',
          warning: 'OSRM 不可达，已使用直线路径',
        })
      } finally {
        if (seq === planSeq.current) setPlanning(false)
      }
    },
    [preset],
  )

  const addWaypoint = useCallback(
    (p: Waypoint) => {
      const next = [...waypoints, { lat: p.lat, lon: p.lon }]
      setWaypoints(next)
      void planRoute(next)
    },
    [waypoints, planRoute],
  )

  const removeWaypoint = useCallback(
    (idx: number) => {
      const next = waypoints.filter((_, i) => i !== idx)
      setWaypoints(next)
      void planRoute(next)
    },
    [waypoints, planRoute],
  )

  const setWaypointsAndPlan = useCallback(
    (pts: Waypoint[], planNow: boolean) => {
      setWaypoints(pts)
      if (planNow) void planRoute(pts)
      else setPlan(null)
    },
    [planRoute],
  )

  const clearCurrentRoute = useCallback(() => {
    setWaypoints([])
    setPlan(null)
  }, [])

  const addCurrentToQueue = useCallback(() => {
    if (!currentSegment) {
      message.warning('先在地图上规划一条路线')
      return
    }
    const seg: QueueSegment = {
      ...currentSegment,
      id: `seg_${Date.now()}_${queue.length}`,
    }
    setQueue((prev) => [...prev, seg])
    setWaypoints([seg.end])
    setPlan(null)
    message.success(`已加入路径队列（${queue.length + 1} 段）`)
  }, [currentSegment, queue.length])

  const removeQueueSegment = useCallback((id: string) => {
    setQueue((prev) => prev.filter((s) => s.id !== id))
  }, [])

  const updateQueueSegment = useCallback(
    (id: string, patch: Partial<Pick<QueueSegment, 'speed_mps' | 'stop_s'>>) => {
      setQueue((prev) => prev.map((s) => (s.id === id ? { ...s, ...patch } : s)))
    },
    [],
  )

  const moveQueueSegment = useCallback((index: number, dir: -1 | 1) => {
    setQueue((prev) => {
      const next = [...prev]
      const target = index + dir
      if (target < 0 || target >= next.length) return prev
      ;[next[index], next[target]] = [next[target], next[index]]
      return next
    })
  }, [])

  const clearQueue = useCallback(() => {
    setQueue([])
    setWaypoints([])
    setPlan(null)
  }, [])

  const loadRoute = useCallback(
    (route: RouteItem) => {
      const coords = route.geometry.coordinates
      if (coords.length < 2) return
      if (route.segments && route.segments.length > 0) {
        const restored: QueueSegment[] = route.segments.map((seg, i) => {
          const segCoords = seg.geometry.coordinates
          return {
            id: `seg_${Date.now()}_${i}`,
            geometry: seg.geometry,
            distance_m: seg.distance_m ?? 0,
            duration_s: seg.duration_s ?? 0,
            start: { lat: segCoords[0][1], lon: segCoords[0][0] },
            end: {
              lat: segCoords[segCoords.length - 1][1],
              lon: segCoords[segCoords.length - 1][0],
            },
            speed_mps: seg.speed_mps,
            stop_s: seg.stop_s,
          }
        })
        setQueue(restored)
        setWaypoints([restored[restored.length - 1].end])
        setPlan(null)
        setLoadRouteOpen(false)
        message.success(`已加载路线「${route.name ?? route.id}」（${restored.length} 段）`)
        return
      }
      const seg: QueueSegment = {
        id: `seg_${Date.now()}`,
        geometry: route.geometry,
        distance_m: route.distance_m,
        duration_s: route.duration_s,
        start: { lat: coords[0][1], lon: coords[0][0] },
        end: {
          lat: coords[coords.length - 1][1],
          lon: coords[coords.length - 1][0],
        },
      }
      setQueue([seg])
      setWaypoints([seg.end])
      setPlan(null)
      setLoadRouteOpen(false)
      message.success(`已加载路线「${route.name ?? route.id}」`)
    },
    [],
  )

  const saveQueue = useCallback(async () => {
    if (!hasRoute) {
      message.warning('路径队列为空')
      return
    }
    const name = queueName.trim() || `route-${new Date().toISOString().slice(0, 19)}`
    try {
      const r = await fetch('/api/v1/routes', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name,
          mode: routeModeForPreset(preset),
          provider: plan?.provider ?? 'manual',
          geometry: combinedGeometry,
          distance_m: combinedDistance,
          duration_s: routeDuration ?? 0,
          steps: [],
          waypoints: segments.flatMap((s) => [s.start, s.end]),
          segments: segments.map((s) => ({
            geometry: s.geometry,
            distance_m: s.distance_m,
            duration_s: s.duration_s,
            speed_mps: s.speed_mps,
            stop_s: s.stop_s,
          })),
        }),
      })
      if (!r.ok) throw new Error(await r.text())
      message.success(`已保存路线「${name}」`)
      setSaveQueueOpen(false)
      setQueueName('')
      getRoutes().then(setRoutes).catch(() => undefined)
    } catch (e) {
      message.error(String(e))
    }
  }, [
    hasRoute,
    queueName,
    preset,
    plan?.provider,
    combinedGeometry,
    combinedDistance,
    routeDuration,
    segments,
    setRoutes,
  ])

  const openLoadRoute = useCallback(() => {
    getRoutes().then(setRoutes).catch(() => setRoutes([]))
    setLoadRouteOpen(true)
  }, [setRoutes])

  return {
    point,
    setStaticPoint,
    preset,
    setPreset,
    motionSpeed,
    setMotionSpeed,
    motionAccel,
    setMotionAccel,
    motionDecel,
    setMotionDecel,
    stopAtEnd,
    setStopAtEnd,
    climbM,
    setClimbM,
    resetMotion: () => {
      setMotionSpeed(null)
      setMotionAccel(null)
      setMotionDecel(null)
      setStopAtEnd(null)
      setClimbM(null)
    },
    waypoints,
    setWaypoints,
    plan,
    setPlan,
    queue,
    setQueue,
    currentSegment,
    segments,
    segmentPayload,
    combinedCoords,
    combinedGeometry,
    combinedDistance,
    hasRoute,
    planning,
    routeDuration,
    motionTrack,
    planRoute,
    addWaypoint,
    removeWaypoint,
    setWaypointsAndPlan,
    clearCurrentRoute,
    addCurrentToQueue,
    removeQueueSegment,
    updateQueueSegment,
    moveQueueSegment,
    clearQueue,
    loadRoute,
    saveQueue,
    saveQueueOpen,
    setSaveQueueOpen,
    loadRouteOpen,
    setLoadRouteOpen,
    queueName,
    setQueueName,
    openLoadRoute,
  }
}

export type RoutePlanApi = ReturnType<typeof useRoutePlan>
