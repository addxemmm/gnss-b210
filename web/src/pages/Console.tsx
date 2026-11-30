import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  Badge,
  Button,
  Card,
  Col,
  Form,
  Input,
  InputNumber,
  Modal,
  Row,
  Select,
  Space,
  Switch,
  Tabs,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd'
import {
  ApiOutlined,
  ClockCircleOutlined,
  EnvironmentOutlined,
  NodeIndexOutlined,
  ReloadOutlined,
  SlidersOutlined,
  WarningOutlined,
} from '@ant-design/icons'
import { DEFAULT_PROVIDER, type MapProviderId } from '../lib/mapProviders'
import { useAppStore } from '../store/appStore'
import {
  getAppSettings,
  getDevices,
  getGnssCapabilities,
  getMotionPresets,
  getQuickLog,
  getRoutes,
  getTimeScales,
  previewMotion,
  saveQuickDefaults,
  startQuickSim,
  stopQuickSim,
  type GnssCapabilities,
  type MotionPreset,
  type QuickDefaults,
  type QuickSession,
  type QuickStartPayload,
  type RouteItem,
  type SdrDriverSpec,
  type SignalProfile,
  type TimeScales,
} from '../lib/api'
import { capabilityIssues, parseOutageWindows } from '../lib/deviceCapabilities'
import { fmtRateMsps, QUICK_STATE_META, toLocalInput, isoFromLocal } from '../lib/format'
import { describeSignalScope, isTxActive } from '../lib/signalScope'
import ConsoleMap, {
  type QueueSegment,
  type RoutePlan,
  type SceneMode,
  type Waypoint,
} from '../components/console/ConsoleMap'
import SignalPickerCard from '../components/console/SignalPickerCard'
import RoutePanel from '../components/console/RoutePanel'
import TimePanel from '../components/console/TimePanel'
import RfTunePanel from '../components/console/RfTunePanel'
import LaunchDock from '../components/console/LaunchDock'

const { Text } = Typography

const DEFAULT_POINT = { lat: -1.2864, lon: 36.8172, alt: 1795 } // Nairobi
const IMPLEMENTED_SIGNAL = 'GPS L1 C/A'

function outsideChina(lat: number, lon: number): boolean {
  return lon < 72.004 || lon > 137.8347 || lat < 0.8293 || lat > 55.8271
}

function routeModeForPreset(preset: string): 'driving' | 'walking' | 'cycling' {
  if (preset === 'walking') return 'walking'
  if (preset === 'cycling' || preset === 'ebike') return 'cycling'
  return 'driving'
}

function straightGeometry(points: Waypoint[]) {
  return {
    type: 'LineString' as const,
    coordinates: points.map((p) => [p.lon, p.lat] as [number, number]),
  }
}

function haversine(a: Waypoint, b: Waypoint): number {
  const R = 6371000
  const dLat = ((b.lat - a.lat) * Math.PI) / 180
  const dLon = ((b.lon - a.lon) * Math.PI) / 180
  const la1 = (a.lat * Math.PI) / 180
  const la2 = (b.lat * Math.PI) / 180
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(la1) * Math.cos(la2) * Math.sin(dLon / 2) ** 2
  return 2 * R * Math.asin(Math.sqrt(h))
}

function lineDistance(points: [number, number][]): number {
  let d = 0
  for (let i = 1; i < points.length; i++) {
    d += haversine(
      { lat: points[i - 1][1], lon: points[i - 1][0] },
      { lat: points[i][1], lon: points[i][0] },
    )
  }
  return d
}

function useClock(active: boolean) {
  const [now, setNow] = useState(Date.now())
  useEffect(() => {
    if (!active) return
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [active])
  return now
}

export default function Console() {
  const status = useAppStore((s) => s.quickStatus)
  const setQuickStatus = useAppStore((s) => s.setQuickStatus)
  const refreshQuickStatus = useAppStore((s) => s.refreshQuickStatus)
  const staticPoint = useAppStore((s) => s.staticPoint)
  const setStaticPoint = useAppStore((s) => s.setStaticPoint)
  const setPage = useAppStore((s) => s.setPage)
  const pendingRoute = useAppStore((s) => s.pendingRoute)
  const setPendingRoute = useAppStore((s) => s.setPendingRoute)

  const [presets, setPresets] = useState<MotionPreset[]>([])
  const [caps, setCaps] = useState<GnssCapabilities | null>(null)
  const [deviceCap, setDeviceCap] = useState<SdrDriverSpec | null>(null)
  const [driverInfo, setDriverInfo] = useState<{ name: string; planned: string[] }>({
    name: '',
    planned: [],
  })
  const [mode, setMode] = useState<SceneMode>('static')
  const [providerId, setProviderId] = useState<MapProviderId>(
    outsideChina(DEFAULT_POINT.lat, DEFAULT_POINT.lon) ? 'osm' : DEFAULT_PROVIDER.id,
  )
  const [waypoints, setWaypoints] = useState<Waypoint[]>([])
  const [plan, setPlan] = useState<RoutePlan | null>(null)
  const [queue, setQueue] = useState<QueueSegment[]>([])
  const [routes, setRoutes] = useState<RouteItem[]>([])
  const [saveQueueOpen, setSaveQueueOpen] = useState(false)
  const [loadRouteOpen, setLoadRouteOpen] = useState(false)
  const [queueName, setQueueName] = useState('')
  const [planning, setPlanning] = useState(false)

  const [preset, setPreset] = useState('car_city')
  const [motionSpeed, setMotionSpeed] = useState<number | null>(null)
  const [motionAccel, setMotionAccel] = useState<number | null>(null)
  const [motionDecel, setMotionDecel] = useState<number | null>(null)
  const [stopAtEnd, setStopAtEnd] = useState<number | null>(null)

  const [signal, setSignal] = useState(IMPLEMENTED_SIGNAL)
  const [duration, setDuration] = useState<number | null>(null)
  const [loop, setLoop] = useState<boolean | null>(null)
  const [routeDuration, setRouteDuration] = useState<number | null>(null)
  const [cn0, setCn0] = useState<number | null>(null)
  const [gain, setGain] = useState<number | null>(null)
  const [atten, setAtten] = useState<number | null>(null)
  const [fs, setFs] = useState<number | null>(null)
  const [galMaxSat, setGalMaxSat] = useState<number | null>(null)
  const [bdsMaxSat, setBdsMaxSat] = useState<number | null>(null)
  const [routeHold, setRouteHold] = useState<number | null>(null)
  const [txChannel, setTxChannel] = useState<0 | 1>(0)
  const [qzssIgnoreHealth, setQzssIgnoreHealth] = useState(false)
  const [outageRaw, setOutageRaw] = useState('')

  const [startMode, setStartMode] = useState<'now' | 'ephemeris' | 'custom'>('now')
  const [customStart, setCustomStart] = useState('')
  const [timeScales, setTimeScales] = useState<TimeScales | null>(null)
  const [tzOffset, setTzOffset] = useState(480)
  const [autoSignalProfile, setAutoSignalProfile] = useState(true)
  const [profileApplied, setProfileApplied] = useState<string | null>(null)
  const [txAfterGenerate, setTxAfterGenerate] = useState(true)
  const [starting, setStarting] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const [defaultsOpen, setDefaultsOpen] = useState(false)
  const [detailTab, setDetailTab] = useState<'point' | 'time' | 'tune'>('point')

  const [logOpen, setLogOpen] = useState(false)
  const [logText, setLogText] = useState('')
  const [logLoading, setLogLoading] = useState(false)

  const [form] = Form.useForm<QuickDefaults>()
  const planSeq = useRef(0)
  const lastProfileSignal = useRef('')
  const startInitialized = useRef(false)

  const point = staticPoint ?? DEFAULT_POINT
  const session: QuickSession | null = status?.session ?? null
  const sessionState = session?.state
  const signalScope = useMemo(
    () => describeSignalScope(session, signal, mode),
    [session, signal, mode],
  )
  const running = signalScope.active
  const clock = useClock(true)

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
        end: {
          lat: coords[coords.length - 1][1],
          lon: coords[coords.length - 1][0],
        },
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

  const defaults = status?.defaults
  const profiles = defaults?.signal_profiles ?? {}
  const activeProfile = profiles[signal]
  const effDuration = duration ?? activeProfile?.duration_s ?? defaults?.defaults.duration_s ?? 90
  const effCn0 = cn0 ?? activeProfile?.cn0 ?? defaults?.defaults.cn0 ?? 45
  const effGain = gain ?? activeProfile?.gain ?? defaults?.defaults.gain ?? 45
  const effAtten = atten ?? activeProfile?.atten_db ?? defaults?.defaults.atten_db ?? 0
  const effLoop = loop ?? activeProfile?.loop ?? defaults?.defaults.loop ?? true
  const effFs = fs ?? activeProfile?.fs ?? defaults?.defaults.fs ?? 2_500_000
  const effGalMax = galMaxSat ?? activeProfile?.gal_max_sat ?? defaults?.defaults.gal_max_sat ?? 8
  const effBdsMax = bdsMaxSat ?? activeProfile?.bds_max_sat ?? defaults?.defaults.bds_max_sat ?? 10
  const effRouteHold = routeHold ?? activeProfile?.route_hold_s ?? defaults?.defaults.route_hold_s ?? 120

  const signalInfo = useMemo(
    () => (caps?.signals ?? []).find((s) => `${s.system} ${s.signal}` === signal),
    [caps, signal],
  )
  const signalImplemented = useMemo(
    () =>
      (caps?.signals ?? []).some(
        (s) => `${s.system} ${s.signal}` === signal && s.status === 'implemented',
      ),
    [caps, signal],
  )
  const effFsUsed = Math.max(effFs, (signalInfo?.min_fs_msps ?? 0) * 1e6)
  const signalFreqHz = (signalInfo?.freq_mhz ?? 0) * 1e6 || defaults?.defaults.freq || 0
  const capIssues = useMemo(
    () =>
      deviceCap && signalFreqHz > 0
        ? capabilityIssues({
            freqHz: signalFreqHz,
            fsHz: effFsUsed,
            gainDb: effGain,
            txChannel,
            cap: deviceCap,
          })
        : [],
    [deviceCap, signalFreqHz, effFsUsed, effGain, txChannel],
  )
  const parsedOutages = useMemo(() => parseOutageWindows(outageRaw), [outageRaw])
  const defaultEph = defaults?.ephemeris
  const now10 = Math.floor(clock / 10_000) * 10_000
  const ephMid = useMemo(() => {
    const first = defaultEph?.first_epoch
    const last = defaultEph?.last_epoch
    if (!first || !last) return ''
    const a = new Date(first).getTime()
    const b = new Date(last).getTime()
    if (Number.isNaN(a) || Number.isNaN(b) || b <= a) return ''
    return new Date(a + (b - a) / 2).toISOString()
  }, [defaultEph?.first_epoch, defaultEph?.last_epoch])

  const startIso =
    startMode === 'custom'
      ? isoFromLocal(customStart, tzOffset)
      : startMode === 'ephemeris'
        ? ephMid
        : new Date(now10).toISOString()

  const ephFirstMs = defaultEph?.first_epoch ? new Date(defaultEph.first_epoch).getTime() : NaN
  const ephLastMs = defaultEph?.last_epoch ? new Date(defaultEph.last_epoch).getTime() : NaN
  const startMs = startIso ? new Date(startIso).getTime() : NaN
  const startWithinEph =
    !defaultEph ||
    (Number.isFinite(ephFirstMs) &&
      Number.isFinite(ephLastMs) &&
      Number.isFinite(startMs) &&
      startMs >= ephFirstMs &&
      startMs <= ephLastMs)

  const applyProfile = useCallback(
    (sig: string, notify: boolean) => {
      const p: SignalProfile | undefined = profiles[sig]
      if (!p) return
      setFs(p.fs)
      setCn0(p.cn0)
      setGain(p.gain)
      setAtten(p.atten_db)
      setDuration(p.duration_s)
      setLoop(p.loop)
      setGalMaxSat(p.gal_max_sat)
      setBdsMaxSat(p.bds_max_sat)
      setRouteHold(p.route_hold_s)
      setProfileApplied(sig)
      if (notify) message.success(`已应用 ${sig} 推荐参数`)
    },
    [profiles],
  )

  const changeSignal = (value: string) => {
    lastProfileSignal.current = value
    setSignal(value)
    if (autoSignalProfile) applyProfile(value, true)
  }

  // A page reload (or a task started from another page) must not keep showing the
  // saved default signal while a different one is on the air. Follow the session
  // once per session id; later manual changes stay untouched (queued next launch).
  const syncedSession = useRef<string | null>(null)
  useEffect(() => {
    if (!running || !session?.signal) return
    if (syncedSession.current === session.id) return
    syncedSession.current = session.id
    if (session.signal !== signal) setSignal(session.signal)
  }, [running, session?.id, session?.signal, signal])

  useEffect(() => {
    if (!autoSignalProfile || !activeProfile || lastProfileSignal.current === signal) return
    lastProfileSignal.current = signal
    applyProfile(signal, false)
  }, [activeProfile, applyProfile, autoSignalProfile, signal])

  useEffect(() => {
    let cancelled = false
    getTimeScales(startIso || undefined)
      .then((s) => {
        if (!cancelled) setTimeScales(s)
      })
      .catch(() => {
        if (!cancelled) setTimeScales(null)
      })
    return () => {
      cancelled = true
    }
  }, [startIso])

  useEffect(() => {
    const configuredStartMode = defaults?.defaults.start_mode
    if (configuredStartMode && !startInitialized.current) {
      startInitialized.current = true
      setStartMode(configuredStartMode)
      if (configuredStartMode === 'custom' && defaults?.defaults.start) {
        setCustomStart(toLocalInput(defaults.defaults.start, tzOffset))
      }
    }
  }, [defaults?.defaults.start_mode, defaults?.defaults.start, tzOffset])

  useEffect(() => {
    void refreshQuickStatus()
  }, [refreshQuickStatus])

  useEffect(() => {
    getMotionPresets().then(setPresets).catch(() => setPresets([]))
    getGnssCapabilities().then(setCaps).catch(() => setCaps(null))
    getDevices()
      .then((d) => {
        const active =
          d.devices.find((x) => x.driver === d.active_driver) ?? d.devices[0]
        setDeviceCap(active?.capabilities ?? null)
        setDriverInfo({
          name: active?.capabilities?.name ?? '',
          planned: d.drivers.filter((x) => x.status !== 'active').map((x) => x.name),
        })
      })
      .catch(() => setDeviceCap(null))
    getRoutes().then(setRoutes).catch(() => setRoutes([]))
    getAppSettings()
      .then((s) => {
        setTzOffset(s.ui.timezone_offset_min)
        setAutoSignalProfile(s.ui.auto_signal_profile)
      })
      .catch(() => setTzOffset(480))
  }, [])

  useEffect(() => {
    const configured = status?.defaults?.defaults?.signal
    // A live session owns the picker (see the session-sync effect above): the
    // saved default must not snap the card back to GPS mid-transmission.
    if (!configured || isTxActive(sessionState)) return
    setSignal(configured)
  }, [status?.defaults?.defaults?.signal])

  useEffect(() => {
    setCn0(null)
    setGain(null)
    setAtten(null)
  }, [
    status?.defaults?.defaults?.cn0,
    status?.defaults?.defaults?.gain,
    status?.defaults?.defaults?.atten_db,
  ])

  const motionProfile = useMemo(() => {
    const p: Record<string, unknown> = { preset }
    if (motionSpeed != null) p.target_speed_mps = motionSpeed
    if (motionAccel != null) p.accel_mps2 = motionAccel
    if (motionDecel != null) p.decel_mps2 = motionDecel
    if (stopAtEnd != null) p.stop_at_end_s = stopAtEnd
    return p
  }, [preset, motionSpeed, motionAccel, motionDecel, stopAtEnd])

  useEffect(() => {
    if (!hasRoute) {
      setRouteDuration(null)
      return
    }
    let cancelled = false
    previewMotion({
      geometry: combinedGeometry,
      segments: segments.map((s) => ({
        geometry: s.geometry,
        speed_mps: s.speed_mps,
        stop_s: s.stop_s,
      })),
      profile: motionProfile,
      altitude_m: point.alt,
      rate_hz: 10,
    })
      .then((r) => {
        if (!cancelled) setRouteDuration(r.duration_s > 0 ? r.duration_s : null)
      })
      .catch(() => {
        if (!cancelled) setRouteDuration(null)
      })
    return () => {
      cancelled = true
    }
  }, [combinedCoords, combinedGeometry, hasRoute, motionProfile, segments, point.alt])

  const loadRoute = useCallback((route: RouteItem) => {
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
  }, [])

  useEffect(() => {
    if (!pendingRoute) return
    setMode('route')
    loadRoute(pendingRoute)
    setPendingRoute(null)
  }, [pendingRoute, loadRoute, setPendingRoute])

  const planRoute = async (pts: Waypoint[]) => {
    if (pts.length < 2) {
      setPlan(null)
      return
    }
    const seq = ++planSeq.current
    setPlanning(true)
    setNotice(null)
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
        if (data.warning) setNotice(data.warning)
      }
    } catch {
      if (seq === planSeq.current) {
        const distance = pts.slice(1).reduce((acc, p, i) => acc + haversine(pts[i], p), 0)
        setPlan({
          geometry: straightGeometry(pts),
          distance_m: distance,
          duration_s: 0,
          provider: 'straight',
          warning: 'OSRM 不可达，已使用直线路径',
        })
        setNotice('OSRM 不可达，已使用直线路径')
      }
    } finally {
      if (seq === planSeq.current) setPlanning(false)
    }
  }

  const addWaypoint = (p: Waypoint) => {
    const next = [...waypoints, { lat: p.lat, lon: p.lon }]
    setWaypoints(next)
    void planRoute(next)
  }

  const removeWaypoint = (idx: number) => {
    const next = waypoints.filter((_, i) => i !== idx)
    setWaypoints(next)
    void planRoute(next)
  }

  const addCurrentToQueue = () => {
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
  }

  const removeQueueSegment = (id: string) => {
    setQueue((prev) => prev.filter((s) => s.id !== id))
  }

  const updateQueueSegment = (
    id: string,
    patch: Partial<Pick<QueueSegment, 'speed_mps' | 'stop_s'>>,
  ) => {
    setQueue((prev) => prev.map((s) => (s.id === id ? { ...s, ...patch } : s)))
  }

  const moveQueueSegment = (index: number, dir: -1 | 1) => {
    setQueue((prev) => {
      const next = [...prev]
      const target = index + dir
      if (target < 0 || target >= next.length) return prev
      ;[next[index], next[target]] = [next[target], next[index]]
      return next
    })
  }

  const clearQueue = () => {
    setQueue([])
    setWaypoints([])
    setPlan(null)
  }

  const saveQueue = async () => {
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
  }

  const startSim = async (overridePoint?: { lat: number; lon: number; alt?: number }) => {
    if (capIssues.length) {
      message.warning(capIssues[0])
      return
    }
    if (parsedOutages.error) {
      message.warning(parsedOutages.error)
      return
    }
    const payloadMode: SceneMode = overridePoint ? 'static' : mode
    if (payloadMode === 'route' && !hasRoute) {
      message.warning('路径模式至少需要两个点，或先加入一条路径队列')
      return
    }
    const first = combinedCoords[0]
    const target =
      payloadMode === 'route' && first
        ? { lat: first[1], lon: first[0], alt: point.alt }
        : overridePoint ?? point

    const payload: QuickStartPayload = {
      mode: payloadMode,
      signal,
      tx_channel: txChannel,
      qzss_ignore_health: signal === 'QZSS L1 C/A' ? qzssIgnoreHealth : undefined,
      outage_windows: parsedOutages.windows.length ? parsedOutages.windows : undefined,
      lat: target.lat,
      lon: target.lon,
      alt: target.alt ?? point.alt ?? 10,
      preset,
      motion_speed_mps: motionSpeed ?? undefined,
      motion_accel_mps2: motionAccel ?? undefined,
      motion_decel_mps2: motionDecel ?? undefined,
      stop_at_end_s: stopAtEnd ?? undefined,
      duration_s: effDuration,
      fs: effFsUsed,
      cn0: effCn0,
      max_sat: activeProfile?.max_sat ?? defaults?.defaults.max_sat ?? 12,
      gal_max_sat: effGalMax,
      bds_max_sat: effBdsMax,
      route_hold_s: effRouteHold,
      start: startMode === 'now' ? undefined : startIso || undefined,
      gain: effGain,
      atten_db: effAtten,
      tx: txAfterGenerate,
      loop: payloadMode === 'static' || payloadMode === 'route' ? effLoop : false,
      geometry:
        payloadMode === 'route'
          ? hasRoute
            ? combinedGeometry
            : straightGeometry(waypoints)
          : null,
      segments:
        payloadMode === 'route'
          ? segments.map((s) => ({
              geometry: s.geometry,
              speed_mps: s.speed_mps,
              stop_s: s.stop_s,
            }))
          : undefined,
    }

    setStarting(true)
    try {
      const s = await startQuickSim(payload)
      message.success(
        payloadMode === 'static'
          ? `静态定位任务已启动（${effDuration}s）`
          : `路径模拟任务已启动（${effDuration}s）`,
      )
      if (status) setQuickStatus({ ...status, session: s })
      void refreshQuickStatus()
    } catch (e) {
      message.error(String(e))
    } finally {
      setStarting(false)
    }
  }

  const stopSim = async () => {
    try {
      await stopQuickSim()
      message.info('已停止发射')
      void refreshQuickStatus()
    } catch (e) {
      message.error(String(e))
    }
  }

  const openDefaults = () => {
    if (!defaults) return
    form.setFieldsValue(defaults.defaults)
    setDefaultsOpen(true)
  }

  const saveDefaults = async () => {
    const values = await form.validateFields()
    try {
      const resolved = await saveQuickDefaults(values)
      if (status) setQuickStatus({ ...status, defaults: resolved })
      setDefaultsOpen(false)
      message.success('默认参数已保存，后续任务直接复用')
    } catch (e) {
      message.error(String(e))
    }
  }

  const fetchQuickLog = async () => {
    setLogLoading(true)
    try {
      const text = await getQuickLog(120)
      setLogText(text || '（暂无日志输出）')
    } catch (e) {
      setLogText(`读取日志失败：${String(e)}`)
    } finally {
      setLogLoading(false)
    }
  }

  const openLogModal = () => {
    setLogOpen(true)
    void fetchQuickLog()
  }

  const device = status?.device
  const st = sessionState
    ? (QUICK_STATE_META[sessionState] ?? QUICK_STATE_META.idle)
    : QUICK_STATE_META.idle

  return (
    <div className="console">
      <div className="console-main">
        <div className="console-statusbar">
          <Badge
            status={
              running
                ? 'processing'
                : sessionState === 'failed'
                  ? 'error'
                  : sessionState === 'done'
                    ? 'success'
                    : 'default'
            }
            text={
              <span className="status-label">
                {signalScope.label}
              </span>
            }
          />
          <Tag color="blue" className="mono-num">
            {fmtRateMsps(effFsUsed)} · CH{txChannel}
          </Tag>
          <Tooltip title="点击管理广播星历">
            <Tag
              icon={<ApiOutlined />}
              color={defaultEph ? 'cyan' : 'warning'}
              style={{ cursor: 'pointer' }}
              onClick={() => setPage('ephemeris')}
            >
              星历：{defaultEph ? defaultEph.filename : '未上传'}
            </Tag>
          </Tooltip>
          <Tag icon={<WarningOutlined />} color={device?.gpsdo ? 'green' : 'gold'}>
            {device?.gpsdo ? '外部 10 MHz/PPS' : '无 GPSDO（短测可用）'}
          </Tag>
          <span style={{ flex: 1 }} />
          <Tag color={st.color}>{st.text}</Tag>
          <Tooltip title="刷新状态">
            <Button size="small" icon={<ReloadOutlined />} onClick={() => void refreshQuickStatus()} />
          </Tooltip>
        </div>

        <ConsoleMap
          mode={mode}
          providerId={providerId}
          point={point}
          waypoints={waypoints}
          plan={plan}
          queue={queue}
          segmentsCount={segments.length}
          routeDistance={combinedDistance}
          routeDuration={routeDuration}
          planning={planning}
          effLoop={effLoop}
          effDuration={effDuration}
          onChangeMode={setMode}
          onChangeProvider={setProviderId}
          onSetStaticPoint={setStaticPoint}
          onAddWaypoint={addWaypoint}
          onSetWaypointsAndPlan={(pts, planNow) => {
            setWaypoints(pts)
            if (planNow) void planRoute(pts)
            else setPlan(null)
          }}
          onClearCurrentRoute={() => {
            setWaypoints([])
            setPlan(null)
          }}
          onReplan={() => void planRoute(waypoints)}
          onStartStaticAt={(p) => void startSim(p)}
          onPickPlaceResult={(item) => {
            const p = { lat: item.lat, lon: item.lon }
            if (mode === 'static') {
              setStaticPoint({ ...p, alt: point.alt })
            } else {
              setWaypoints([p])
              setPlan(null)
            }
            message.success(`已定位：${item.label}`)
          }}
        />
      </div>

      <aside className="console-side">
        <SignalPickerCard
          mode={mode}
          signal={signal}
          running={signalScope.active}
          runningSignal={signalScope.liveSignal}
          runningMode={signalScope.liveMode}
          lastSignal={signalScope.lastSignal}
          caps={caps}
          profiles={profiles}
          activeProfile={activeProfile}
          signalInfo={signalInfo}
          signalImplemented={signalImplemented}
          effFsUsed={effFsUsed}
          effDuration={effDuration}
          effCn0={effCn0}
          effGain={effGain}
          effAtten={effAtten}
          effLoop={effLoop}
          defaultEph={defaultEph}
          profileApplied={profileApplied}
          onChangeSignal={changeSignal}
          onSyncSignal={changeSignal}
          onApplyProfile={(sig) => applyProfile(sig, true)}
          onOpenDefaults={openDefaults}
          onOpenSettings={() => setPage('settings')}
          onOpenEphemeris={() => setPage('ephemeris')}
        />

        <Card
          size="small"
          className="console-card side-tabs-card"
          styles={{ body: { padding: '2px 12px 8px' } }}
        >
          <Tabs
            size="small"
            activeKey={detailTab}
            onChange={(k) => setDetailTab(k as 'point' | 'time' | 'tune')}
            items={[
              {
                key: 'point',
                label: (
                  <Space size={4}>
                    {mode === 'static' ? <EnvironmentOutlined /> : <NodeIndexOutlined />}
                    <span>{mode === 'static' ? '定位点' : '运动'}</span>
                  </Space>
                ),
                children: (
                  <RoutePanel
                    mode={mode}
                    point={point}
                    defaultPoint={DEFAULT_POINT}
                    presets={presets}
                    preset={preset}
                    motionSpeed={motionSpeed}
                    motionAccel={motionAccel}
                    motionDecel={motionDecel}
                    stopAtEnd={stopAtEnd}
                    queue={queue}
                    currentSegment={currentSegment}
                    segmentsCount={segments.length}
                    waypoints={waypoints}
                    hasRoute={hasRoute}
                    onChangeStaticPoint={setStaticPoint}
                    onChangePreset={setPreset}
                    onChangeMotionSpeed={setMotionSpeed}
                    onChangeMotionAccel={setMotionAccel}
                    onChangeMotionDecel={setMotionDecel}
                    onChangeStopAtEnd={setStopAtEnd}
                    onResetMotionOverrides={() => {
                      setMotionSpeed(null)
                      setMotionAccel(null)
                      setMotionDecel(null)
                      setStopAtEnd(null)
                    }}
                    onAddCurrentToQueue={addCurrentToQueue}
                    onMoveQueueSegment={moveQueueSegment}
                    onRemoveQueueSegment={removeQueueSegment}
                    onUpdateQueueSegment={updateQueueSegment}
                    onClearQueue={clearQueue}
                    onRemoveWaypoint={removeWaypoint}
                    onOpenLoadRoute={() => {
                      getRoutes().then(setRoutes).catch(() => setRoutes([]))
                      setLoadRouteOpen(true)
                    }}
                    onOpenSaveQueue={() => setSaveQueueOpen(true)}
                  />
                ),
              },
              {
                key: 'time',
                label: (
                  <Space size={4}>
                    <ClockCircleOutlined />
                    <span>仿真时间</span>
                  </Space>
                ),
                children: (
                  <TimePanel
                    startMode={startMode}
                    customStart={customStart}
                    startIso={startIso}
                    ephMid={ephMid}
                    timeScales={timeScales}
                    tzOffset={tzOffset}
                    defaultEph={defaultEph}
                    startWithinEph={startWithinEph}
                    onChangeStartMode={setStartMode}
                    onChangeCustomStart={setCustomStart}
                  />
                ),
              },
              {
                key: 'tune',
                label: (
                  <Space size={4}>
                    <SlidersOutlined />
                    <span>微调</span>
                  </Space>
                ),
                children: (
                  <RfTunePanel
                    signal={signal}
                    effCn0={effCn0}
                    effGain={effGain}
                    effAtten={effAtten}
                    txChannel={txChannel}
                    qzssIgnoreHealth={qzssIgnoreHealth}
                    outageRaw={outageRaw}
                    outageError={parsedOutages.error}
                    hasActiveProfile={Boolean(activeProfile)}
                    warnings={status?.warnings}
                    gainMin={deviceCap?.gain_min_db ?? 0}
                    gainMax={deviceCap?.gain_max_db ?? 89.75}
                    txChannels={deviceCap?.tx_channels ?? 2}
                    capabilityIssues={capIssues}
                    driverName={driverInfo.name}
                    plannedDrivers={driverInfo.planned}
                    onChangeCn0={setCn0}
                    onChangeGain={setGain}
                    onChangeAtten={setAtten}
                    onChangeTxChannel={setTxChannel}
                    onChangeQzssIgnoreHealth={setQzssIgnoreHealth}
                    onChangeOutageRaw={setOutageRaw}
                    onResetProfile={() => applyProfile(signal, true)}
                  />
                ),
              },
            ]}
          />
        </Card>

        <LaunchDock
          mode={mode}
          effLoop={effLoop}
          txAfterGenerate={txAfterGenerate}
          effDuration={effDuration}
          effRouteHold={effRouteHold}
          routeDuration={routeDuration}
          hasRoute={hasRoute}
          startMode={startMode}
          startIso={startIso}
          starting={starting}
          session={session}
          tzOffset={tzOffset}
          clock={clock}
          notice={notice}
          capabilityIssues={capIssues}
          onChangeLoop={setLoop}
          onChangeTxAfterGenerate={setTxAfterGenerate}
          onChangeDuration={setDuration}
          onStart={() => void startSim()}
          onStop={() => void stopSim()}
          onOpenLog={openLogModal}
        />
      </aside>

      <Modal
        title="默认参数（保存后所有任务复用）"
        open={defaultsOpen}
        onCancel={() => setDefaultsOpen(false)}
        onOk={saveDefaults}
        okText="保存"
        width={560}
      >
        <Form form={form} layout="vertical" style={{ marginTop: 12 }}>
          <Form.Item name="ephemeris_id" label="星历文件">
            <Select
              allowClear
              placeholder={
                defaults?.ephemeris
                  ? `自动使用最新：${defaults.ephemeris.filename}`
                  : '自动使用最新上传'
              }
              options={(defaults?.available_ephemeris ?? []).map((e) => ({
                value: e.id,
                label: `${e.filename} · ${e.first_epoch?.slice(0, 16).replace('T', ' ') ?? ''}`,
              }))}
            />
          </Form.Item>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item name="duration_s" label="默认时长 s">
                <InputNumber min={5} max={600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item name="cn0" label="C/N0 dB-Hz">
                <InputNumber min={20} max={60} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item name="fs" label="采样率 Msps">
                <Select
                  options={[
                    { value: 2_046_000, label: '2.046 Msps（GPS L1C/L2C / BeiDou B1C）' },
                    { value: 2_500_000, label: '2.5 Msps（GPS/Galileo）' },
                    { value: 4_092_000, label: '4.092 Msps（BeiDou B1I / B2I）' },
                    { value: 5_000_000, label: '5 Msps' },
                    { value: 10_000_000, label: '10 Msps（GLONASS G1 / G2）' },
                    {
                      value: 20_460_000,
                      label: '20.46 Msps（GPS L5 / B1C / B2a / B2b / B3I / Galileo E5a/E5b）',
                    },
                  ]}
                />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item name="gain" label="发射增益 dB（B210 0–89.75）">
                <InputNumber min={0} max={89.75} step={0.25} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item name="max_sat" label="最多卫星数">
                <InputNumber min={4} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item name="bds_max_sat" label="BeiDou 最多卫星数">
                <InputNumber min={4} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item name="atten_db" label="数字衰减 dB（手机贴太近才用）">
                <InputNumber min={0} max={90} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item name="route_hold_s" label="路线起始保持 s">
                <InputNumber min={0} max={300} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Form.Item name="elev_mask" label="仰角门限 deg">
            <InputNumber min={0} max={45} style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item name="start_mode" label="信号起始时间">
            <Select
              options={[
                { value: 'now', label: '当前时间（实时，推荐手机测试）' },
                { value: 'ephemeris', label: '星历有效期中点（可重复）' },
                { value: 'custom', label: '自定义' },
              ]}
            />
          </Form.Item>
          <Form.Item noStyle shouldUpdate={(a, b) => a.start_mode !== b.start_mode}>
            {({ getFieldValue }) =>
              getFieldValue('start_mode') === 'custom' ? (
                <Form.Item name="start" label="自定义起始时间（UTC ISO）">
                  <Input placeholder="2026-11-22T12:00:00Z" />
                </Form.Item>
              ) : null
            }
          </Form.Item>
          <Form.Item name="tx_after_generate" label="生成后立即发射" valuePropName="checked">
            <Switch />
          </Form.Item>
          <Form.Item name="loop" label="默认持续发射（直到手动停止）" valuePropName="checked">
            <Switch />
          </Form.Item>
        </Form>
      </Modal>

      <Modal
        title="保存路径队列"
        open={saveQueueOpen}
        onCancel={() => setSaveQueueOpen(false)}
        onOk={saveQueue}
        okText="保存"
        okButtonProps={{ disabled: !hasRoute }}
      >
        <Space direction="vertical" size={8} style={{ width: '100%', marginTop: 10 }}>
          <Input
            value={queueName}
            onChange={(e) => setQueueName(e.target.value)}
            placeholder={`route-${new Date().toISOString().slice(0, 10)}`}
            onPressEnter={saveQueue}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            <span className="mono-num">
              {segments.length} 段 · {(combinedDistance / 1000).toFixed(2)} km
            </span>{' '}
            · 保存后可在「已存」里重新加载。
          </Text>
        </Space>
      </Modal>

      <Modal
        title="已保存的路径"
        open={loadRouteOpen}
        onCancel={() => setLoadRouteOpen(false)}
        footer={null}
        width={520}
      >
        <div className="route-picker">
          {routes.length === 0 ? (
            <Text type="secondary">还没有保存的路径。规划好路线后点「保存」。</Text>
          ) : (
            routes.map((route) => (
              <button
                key={route.id}
                type="button"
                className="route-pick-row"
                onClick={() => loadRoute(route)}
              >
                <span className="route-pick-name">{route.name ?? route.id}</span>
                <span className="route-pick-meta mono-num">
                  {(route.distance_m / 1000).toFixed(2)} km ·{' '}
                  {Math.max(1, Math.round(route.duration_s / 60))} min
                </span>
              </button>
            ))
          )}
        </div>
      </Modal>

      <Modal
        title="快速模拟实时日志"
        open={logOpen}
        onCancel={() => setLogOpen(false)}
        width={760}
        footer={
          <Space>
            <Button
              icon={<ReloadOutlined />}
              loading={logLoading}
              onClick={() => void fetchQuickLog()}
            >
              刷新
            </Button>
            <Button type="primary" onClick={() => setLogOpen(false)}>
              关闭
            </Button>
          </Space>
        }
      >
        <pre className="log-terminal">{logText || (logLoading ? '正在加载日志…' : '（暂无日志）')}</pre>
      </Modal>
    </div>
  )
}
