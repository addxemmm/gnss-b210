import { useEffect, useMemo, useRef, useState } from 'react'
import {
  AutoComplete,
  Badge,
  Button,
  Card,
  Col,
  Collapse,
  Divider,
  Form,
  Input,
  InputNumber,
  Modal,
  Progress,
  Row,
  Segmented,
  Select,
  Slider,
  Space,
  Switch,
  Tabs,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd'
import {
  AimOutlined,
  ArrowDownOutlined,
  ArrowUpOutlined,
  ControlOutlined,
  DeleteOutlined,
  EnvironmentOutlined,
  ExperimentOutlined,
  FolderOpenOutlined,
  GlobalOutlined,
  PauseCircleOutlined,
  PlayCircleFilled,
  PlusOutlined,
  ReloadOutlined,
  SaveOutlined,
  SearchOutlined,
  SettingOutlined,
  ThunderboltOutlined,
  WarningOutlined,
} from '@ant-design/icons'
import {
  CircleMarker,
  MapContainer,
  Polyline,
  TileLayer,
  useMap,
  useMapEvents,
} from 'react-leaflet'
import 'leaflet/dist/leaflet.css'
import { DEFAULT_PROVIDER, MAP_PROVIDERS, providerById, type MapProviderId } from '../lib/mapProviders'
import { fromWgs84, toWgs84, type LatLon } from '../lib/coords'
import { useAppStore } from '../store/appStore'
import {
  geocode,
  getAppSettings,
  getGnssCapabilities,
  getMotionPresets,
  getQuickStatus,
  getRoutes,
  getTimeScales,
  previewMotion,
  saveQuickDefaults,
  startQuickSim,
  stopQuickSim,
  type GeoResult,
  type GnssCapabilities,
  type GnssSignal,
  type MotionPreset,
  type QuickDefaults,
  type QuickSession,
  type QuickStatus,
  type RouteItem,
  type SignalProfile,
  type TimeScales,
} from '../lib/api'

const { Text } = Typography

type Waypoint = LatLon & { alt?: number }
type SceneMode = 'static' | 'route'

type RoutePlan = {
  geometry: { type: 'LineString'; coordinates: [number, number][] }
  distance_m: number
  duration_s: number
  provider: string
  warning?: string
}

type QueueSegment = {
  id: string
  geometry: RoutePlan['geometry']
  distance_m: number
  duration_s: number
  start: Waypoint
  end: Waypoint
  speed_mps?: number
  stop_s?: number
}

const PRESET_META: Record<string, { label: string; emoji: string }> = {
  walking: { label: '步行', emoji: '🚶' },
  cycling: { label: '骑行', emoji: '🚴' },
  ebike: { label: '电助力', emoji: '🛵' },
  motorcycle: { label: '摩托', emoji: '🏍️' },
  car_city: { label: '城市汽车', emoji: '🚗' },
  car_highway: { label: '高速汽车', emoji: '🛣️' },
  truck: { label: '卡车公交', emoji: '🚚' },
  train: { label: '火车', emoji: '🚆' },
  drone: { label: '无人机', emoji: '🛸' },
  boat: { label: '船', emoji: '⛵' },
}

const DURATIONS = [30, 60, 90, 180, 300]
const DEFAULT_POINT = { lat: -1.2864, lon: 36.8172, alt: 1795 } // Nairobi
const IMPLEMENTED_SIGNAL = 'GPS L1 C/A'
const QUEUE_COLORS = ['#1677ff', '#13c2c2', '#722ed1', '#eb2f96', '#fa8c16', '#52c41a']

/** Display order/labels for the constellation-first signal picker. */
const CONSTELLATION_META: Record<string, { label: string; order: number; dot: string }> = {
  GPS: { label: 'GPS', order: 0, dot: 'gps' },
  Galileo: { label: 'Galileo', order: 1, dot: 'galileo' },
  BeiDou: { label: 'BeiDou 北斗', order: 2, dot: 'beidou' },
  GLONASS: { label: 'GLONASS', order: 3, dot: 'glonass' },
  QZSS: { label: 'QZSS', order: 4, dot: 'qzss' },
}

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

function haversine(a: Waypoint, b: Waypoint): number {
  const R = 6371000
  const dLat = ((b.lat - a.lat) * Math.PI) / 180
  const dLon = ((b.lon - a.lon) * Math.PI) / 180
  const la1 = (a.lat * Math.PI) / 180
  const la2 = (b.lat * Math.PI) / 180
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(la1) * Math.cos(la2) * Math.sin(dLon / 2) ** 2
  return 2 * R * Math.asin(Math.sqrt(h))
}

function fmtUtc(iso: string | null | undefined): string {
  if (!iso) return '—'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  return d.toISOString().slice(0, 19).replace('T', ' ') + ' UTC'
}

function toLocalInput(iso: string, offsetMin = 480): string {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  const shifted = new Date(d.getTime() + offsetMin * 60_000)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${shifted.getUTCFullYear()}-${pad(shifted.getUTCMonth() + 1)}-${pad(
    shifted.getUTCDate(),
  )}T${pad(shifted.getUTCHours())}:${pad(shifted.getUTCMinutes())}:${pad(
    shifted.getUTCSeconds(),
  )}`
}

function isoFromLocal(value: string, offsetMin = 480): string {
  if (!value) return ''
  const m = value.match(/^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?/)
  if (!m) return ''
  const ms = Date.UTC(
    Number(m[1]),
    Number(m[2]) - 1,
    Number(m[3]),
    Number(m[4]),
    Number(m[5]),
    Number(m[6] ?? 0),
  )
  return new Date(ms - offsetMin * 60_000).toISOString()
}

function fmtOffset(iso: string | null | undefined, offsetMin: number): string {
  if (!iso) return '—'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  const shifted = new Date(d.getTime() + offsetMin * 60_000)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${shifted.getUTCFullYear()}-${pad(shifted.getUTCMonth() + 1)}-${pad(
    shifted.getUTCDate(),
  )} ${pad(shifted.getUTCHours())}:${pad(shifted.getUTCMinutes())}:${pad(
    shifted.getUTCSeconds(),
  )}`
}

function fmtOffsetLabel(offsetMin: number): string {
  const sign = offsetMin >= 0 ? '+' : '-'
  const abs = Math.abs(offsetMin)
  const h = Math.floor(abs / 60)
  const m = abs % 60
  return m ? `UTC${sign}${h}:${String(m).padStart(2, '0')}` : `UTC${sign}${h}`
}

function fmtTow(tow: number): string {
  return `${tow.toFixed(1)} s`
}

function shortState(state?: string): { text: string; color: string } {
  switch (state) {
    case 'queued':
      return { text: '排队', color: 'blue' }
    case 'generating':
      return { text: '生成信号', color: 'processing' }
    case 'starting_tx':
      return { text: '打开 B210', color: 'processing' }
    case 'transmitting':
      return { text: '正在发射', color: 'success' }
    case 'ready':
      return { text: '已生成', color: 'default' }
    case 'done':
      return { text: '已完成', color: 'success' }
    case 'failed':
      return { text: '失败', color: 'error' }
    case 'stopped':
      return { text: '已停止', color: 'default' }
    default:
      return { text: '空闲', color: 'default' }
  }
}

function FlyTo({ lat, lon }: { lat: number; lon: number }) {
  const map = useMap()
  useEffect(() => {
    map.setView([lat, lon], map.getZoom(), { animate: true })
  }, [lat, lon, map])
  return null
}

function FitRoute({ positions }: { positions: [number, number][] }) {
  const map = useMap()
  useEffect(() => {
    if (positions.length > 1) {
      map.fitBounds(positions as [number, number][], { padding: [50, 50], maxZoom: 16 })
    }
  }, [positions, map])
  return null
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
  const [status, setStatus] = useState<QuickStatus | null>(null)
  const [presets, setPresets] = useState<MotionPreset[]>([])
  const [caps, setCaps] = useState<GnssCapabilities | null>(null)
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
  const [geoOptions, setGeoOptions] = useState<
    Array<{ value: string; label: string; lat: number; lon: number }>
  >([])
  const [geoValue, setGeoValue] = useState('')
  const [geoLoading, setGeoLoading] = useState(false)
  const geoSeq = useRef(0)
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
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; lat: number; lon: number } | null>(
    null,
  )
  const [form] = Form.useForm<QuickDefaults>()
  const planSeq = useRef(0)
  const lastProfileSignal = useRef('')
  const startInitialized = useRef(false)

  const staticPoint = useAppStore((s) => s.staticPoint)
  const setStaticPoint = useAppStore((s) => s.setStaticPoint)
  const setPage = useAppStore((s) => s.setPage)
  const point = staticPoint ?? DEFAULT_POINT

  const session: QuickSession | null = status?.session ?? null
  const sessionState = session?.state
  const running = ['queued', 'generating', 'starting_tx', 'transmitting'].includes(
    sessionState ?? '',
  )
  const clock = useClock(true)

  const provider = providerById(providerId)
  const centerWgs = mode === 'static' ? point : waypoints[0] ?? point
  const center = fromWgs84(centerWgs.lat, centerWgs.lon, provider.crs)

  const displayStatic = fromWgs84(point.lat, point.lon, provider.crs)
  const displayWaypoints = useMemo(
    () => waypoints.map((w) => fromWgs84(w.lat, w.lon, provider.crs)),
    [waypoints, provider.crs],
  )
  const displayRoute = useMemo(() => {
    if (!plan) return []
    return plan.geometry.coordinates.map(([lon, lat]) => {
      const p = fromWgs84(lat, lon, provider.crs)
      return [p.lat, p.lon] as [number, number]
    })
  }, [plan, provider.crs])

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

  const displayQueue = useMemo(
    () =>
      queue.map((seg) =>
        seg.geometry.coordinates.map(([lon, lat]) => {
          const p = fromWgs84(lat, lon, provider.crs)
          return [p.lat, p.lon] as [number, number]
        }),
      ),
    [queue, provider.crs],
  )

  const fitPositions = useMemo(() => {
    const all = [...displayQueue.flat(), ...displayRoute]
    if (all.length > 1) return all
    return displayWaypoints.map((p) => [p.lat, p.lon] as [number, number])
  }, [displayQueue, displayRoute, displayWaypoints])

  const defaults = status?.defaults
  const profiles = defaults?.signal_profiles ?? {}
  const activeProfile = profiles[signal]
  const effDuration = duration ?? activeProfile?.duration_s ?? defaults?.defaults.duration_s ?? 90
  const effCn0 = cn0 ?? activeProfile?.cn0 ?? defaults?.defaults.cn0 ?? 45
  const effGain = gain ?? activeProfile?.gain ?? defaults?.defaults.gain ?? 85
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
  const effFsUsed = Math.max(effFs, (signalInfo?.min_fs_msps ?? 0) * 1e6)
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

  const applyProfile = (sig: string, notify: boolean) => {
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
  }

  const changeSignal = (value: string) => {
    lastProfileSignal.current = value
    setSignal(value)
    if (autoSignalProfile) applyProfile(value, true)
  }

  useEffect(() => {
    if (!autoSignalProfile || !activeProfile || lastProfileSignal.current === signal) return
    lastProfileSignal.current = signal
    applyProfile(signal, false)
  }, [activeProfile, signal])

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
    const mode = defaults?.defaults.start_mode
    if (mode && !startInitialized.current) {
      startInitialized.current = true
      setStartMode(mode)
      if (mode === 'custom' && defaults?.defaults.start) {
        setCustomStart(toLocalInput(defaults.defaults.start, tzOffset))
      }
    }
  }, [defaults?.defaults.start_mode, defaults?.defaults.start, tzOffset])

  const refresh = async () => {
    try {
      setStatus(await getQuickStatus())
    } catch {
      /* keep last known status */
    }
  }

  useEffect(() => {
    refresh()
    const t = setInterval(refresh, 2500)
    return () => clearInterval(t)
  }, [])

  useEffect(() => {
    getMotionPresets().then(setPresets).catch(() => setPresets([]))
    getGnssCapabilities().then(setCaps).catch(() => setCaps(null))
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
    if (configured) setSignal(configured)
  }, [status?.defaults?.defaults?.signal])

  // If the saved defaults change, drop stale per-task overrides so the
  // sliders (and the next start request) really use the new defaults.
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

  // Expected motion duration for the queued route + preset.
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

  const signalImplemented = useMemo(
    () =>
      (caps?.signals ?? []).some(
        (s) => `${s.system} ${s.signal}` === signal && s.status === 'implemented',
      ),
    [caps, signal],
  )

  const implementedSignals = useMemo(
    () => (caps?.signals ?? []).filter((s) => s.status === 'implemented'),
    [caps],
  )

  // Group implemented signals by constellation so the picker shows one big
  // title per system plus a dropdown for that system's sub-protocols.
  const signalGroups = useMemo(() => {
    const map = new Map<string, GnssSignal[]>()
    for (const s of implementedSignals) {
      const list = map.get(s.system)
      if (list) list.push(s)
      else map.set(s.system, [s])
    }
    return [...map.entries()]
      .sort(
        (a, b) =>
          (CONSTELLATION_META[a[0]]?.order ?? 99) - (CONSTELLATION_META[b[0]]?.order ?? 99),
      )
      .map(([system, signals]) => ({
        system,
        label: CONSTELLATION_META[system]?.label ?? system,
        dot: CONSTELLATION_META[system]?.dot ?? system.toLowerCase(),
        signals,
      }))
  }, [implementedSignals])

  const activeSystem = useMemo(
    () =>
      implementedSignals.find((s) => `${s.system} ${s.signal}` === signal)?.system ??
      signalGroups[0]?.system ??
      'GPS',
    [implementedSignals, signal, signalGroups],
  )
  const activeGroup = signalGroups.find((g) => g.system === activeSystem)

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
    planRoute(next)
  }

  const removeWaypoint = (idx: number) => {
    const next = waypoints.filter((_, i) => i !== idx)
    setWaypoints(next)
    planRoute(next)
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

  const loadRoute = (route: RouteItem) => {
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
  }

  const searchPlace = (value: string) => {
    const term = value.trim()
    if (term.length < 2) {
      setGeoOptions([])
      return
    }
    const seq = ++geoSeq.current
    setGeoLoading(true)
    window.setTimeout(async () => {
      if (seq !== geoSeq.current) return
      try {
        const items: GeoResult[] = await geocode(term)
        if (seq !== geoSeq.current) return
        setGeoOptions(
          items.map((item, i) => ({
            value: String(i),
            label: item.name,
            lat: item.lat,
            lon: item.lon,
          })),
        )
      } catch {
        if (seq === geoSeq.current) setGeoOptions([])
      } finally {
        if (seq === geoSeq.current) setGeoLoading(false)
      }
    }, 600)
  }

  const pickPlace = (value: string) => {
    const item = geoOptions.find((o) => o.value === value)
    if (!item) return
    const p = { lat: item.lat, lon: item.lon }
    if (mode === 'static') {
      setStaticPoint({ ...p, alt: point.alt })
    } else {
      setWaypoints([p])
      setPlan(null)
    }
    setGeoOptions([])
    message.success(`已定位：${item.label}`)
  }

  const startSim = async (overridePoint?: { lat: number; lon: number; alt?: number }) => {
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
    const payload = {
      mode: payloadMode,
      signal,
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
      setStatus((prev) => (prev ? { ...prev, session: s } : prev))
      refresh()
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
      refresh()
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
      setStatus((prev) => (prev ? { ...prev, defaults: resolved } : prev))
      setDefaultsOpen(false)
      message.success('默认参数已保存，后续任务直接复用')
    } catch (e) {
      message.error(String(e))
    }
  }

  const device = status?.device
  const deviceOk = !!device?.found && !!device?.fpga_ok
  const st = shortState(sessionState)
  const progressPct = Math.round((session?.progress ?? 0) * 100)
  const txElapsed =
    session?.tx_sent_s ??
    (sessionState === 'transmitting' && session?.tx_started_at
      ? Math.max(0, (clock - new Date(session.tx_started_at).getTime()) / 1000)
      : 0)
  const txDuration = session?.tx_duration_s ?? effDuration
  const txPct = Math.min(100, Math.round((txElapsed / Math.max(1, txDuration)) * 100))
  const genStart = session?.generated_started_at
    ? new Date(session.generated_started_at).getTime()
    : null
  const genEnd = session?.generated_ended_at
    ? new Date(session.generated_ended_at).getTime()
    : clock
  const genElapsed = genStart ? Math.max(0, (genEnd - genStart) / 1000) : 0
  const prebufferElapsed =
    genStart && session?.tx_started_at
      ? Math.max(0, (new Date(session.tx_started_at).getTime() - genStart) / 1000)
      : genElapsed
  const isLive = !!session?.live

  const routeDistance = combinedDistance

  return (
    <div className="console">
      <div className="console-main">
        <div className="console-statusbar">
          <Badge
            status={!status ? 'default' : deviceOk ? 'success' : 'error'}
            text={
              <span className="status-label">
                {!status
                  ? '正在检测设备…'
                  : `${device?.found ? 'B210 已连接' : 'B210 未发现'}${
                      device?.serial ? ` · ${device.serial}` : ''
                    }`}
              </span>
            }
          />
          <Tag color={!status ? 'default' : device?.usb?.includes('5000') ? 'green' : 'default'}>
            USB {!status ? '—' : device?.usb?.includes('5000') ? '3.0' : device?.usb ?? '—'}
          </Tag>
          <Tag color={!status ? 'default' : device?.fpga_ok ? 'green' : 'red'}>
            FPGA {!status ? '检测中' : device?.fpga_ok ? '校验通过' : '未通过'}
          </Tag>
          <Tag color={!status ? 'default' : status.tx_allowed ? 'geekblue' : 'orange'}>
            {!status ? '检测中' : status.tx_allowed ? '发射已解锁' : '仅生成（未解锁 TX）'}
          </Tag>
          <Tag icon={<WarningOutlined />} color={device?.gpsdo ? 'green' : 'gold'}>
            {device?.gpsdo ? '外部 10 MHz/PPS' : '无 GPSDO（短测可用）'}
          </Tag>
          {status?.disk_free_gb != null && (
            <Tag color={status.disk_free_gb < 20 ? 'orange' : 'default'}>
              磁盘 {status.disk_free_gb.toFixed(0)} GB
            </Tag>
          )}
          <span style={{ flex: 1 }} />
          <Tag color={st.color}>{st.text}</Tag>
          <Tooltip title="刷新设备与任务状态">
            <Button size="small" icon={<ReloadOutlined />} onClick={refresh} />
          </Tooltip>
        </div>

        <div className="console-map">
          <MapContainer
            key={provider.id}
            center={[center.lat, center.lon] as [number, number]}
            zoom={13}
            className="console-map-canvas"
            scrollWheelZoom
          >
            <TileLayer
              key={provider.id}
              url={provider.url}
              subdomains={provider.subdomains ?? ['a', 'b', 'c']}
              attribution={provider.attribution}
              maxZoom={provider.maxZoom}
            />
            <MapEvents
              crs={provider.crs}
              onPick={(p, ctx) => {
                setCtxMenu(null)
                if (ctx) {
                  setCtxMenu(ctx)
                  return
                }
                if (mode === 'static') {
                  setStaticPoint({ lat: p.lat, lon: p.lon, alt: point.alt })
                  message.success(`静态点 ${p.lat.toFixed(6)}, ${p.lon.toFixed(6)}`)
                } else {
                  addWaypoint(p)
                }
              }}
            />
            {mode === 'static' && <FlyTo lat={center.lat} lon={center.lon} />}
            {mode === 'route' && <FitRoute positions={fitPositions} />}
            {mode === 'static' ? (
              <CircleMarker
                center={[displayStatic.lat, displayStatic.lon] as [number, number]}
                radius={10}
                pathOptions={{ color: '#1677ff', fillColor: '#1677ff', fillOpacity: 0.9 }}
              />
            ) : (
              <>
                {displayQueue.map((line, i) => (
                  <Polyline
                    key={`queue-${i}`}
                    positions={line}
                    pathOptions={{
                      color: QUEUE_COLORS[i % QUEUE_COLORS.length],
                      weight: 6,
                      opacity: 0.95,
                    }}
                  />
                ))}
                {displayWaypoints.map((p, i) => (
                  <CircleMarker
                    key={`${p.lat}-${p.lon}-${i}`}
                    center={[p.lat, p.lon] as [number, number]}
                    radius={7}
                    pathOptions={{ color: '#1677ff', fillColor: '#fff', fillOpacity: 1, weight: 3 }}
                  />
                ))}
                {displayRoute.length > 1 && (
                  <Polyline positions={displayRoute} pathOptions={{ color: '#13c2c2', weight: 5 }} />
                )}
              </>
            )}
          </MapContainer>

          <div className="console-overlay console-overlay-tl">
            <Segmented
              value={mode}
              onChange={(v) => {
                setMode(v as SceneMode)
                setCtxMenu(null)
              }}
              options={[
                { label: '📍 静态点定位', value: 'static' },
                { label: '🛣️ 路径运动', value: 'route' },
              ]}
            />
          </div>

          <div className="console-overlay console-overlay-search">
            <AutoComplete
              value={geoValue}
              options={geoOptions}
              style={{ width: 268 }}
              onSearch={searchPlace}
              onChange={(v) => setGeoValue(v)}
              onSelect={(v) => {
                pickPlace(String(v))
                setGeoValue('')
              }}
              notFoundContent={geoLoading ? '搜索中…' : null}
            >
              <Input
                size="small"
                allowClear
                prefix={<SearchOutlined />}
                placeholder="搜索地点（如 Nairobi）"
              />
            </AutoComplete>
          </div>

          <div className="console-overlay console-overlay-tr">
            <Select
              size="small"
              value={providerId}
              style={{ width: 210 }}
              onChange={(v) => setProviderId(v)}
              options={MAP_PROVIDERS.map((p) => ({ value: p.id, label: p.name }))}
            />
          </div>

          <div className="console-overlay console-overlay-bl">
            <span className="map-hint">
              {mode === 'static'
                ? '点击地图选点 · 右键可一键启动静态模拟'
                : planning
                  ? '正在规划路线…'
                  : '点击地图添加航点（自动规划路线）· 右键设为静态点'}
            </span>
          </div>

          {ctxMenu && (
            <div className="ctx-menu" style={{ left: ctxMenu.x, top: ctxMenu.y }}>
              <button
                onClick={() => {
                  const p = { lat: ctxMenu.lat, lon: ctxMenu.lon, alt: point.alt }
                  setStaticPoint(p)
                  setCtxMenu(null)
                  startSim(p)
                }}
              >
                🎯 在此启动静态{effLoop ? '持续' : ''}模拟（
                {effLoop ? '直到停止' : `${effDuration}s`}）
              </button>
              <button
                onClick={() => {
                  setStaticPoint({ lat: ctxMenu.lat, lon: ctxMenu.lon, alt: point.alt })
                  setMode('static')
                  setCtxMenu(null)
                  message.success('已设为静态点，点「开始模拟」')
                }}
              >
                📍 仅设为静态点
              </button>
              {mode === 'route' && (
                <>
                  <button
                    onClick={() => {
                      setWaypoints([{ lat: ctxMenu.lat, lon: ctxMenu.lon }])
                      setPlan(null)
                      setCtxMenu(null)
                      message.success('已设为路径起点，再点地图添加终点')
                    }}
                  >
                    🟢 设为起点
                  </button>
                  <button
                    onClick={() => {
                      const p = { lat: ctxMenu.lat, lon: ctxMenu.lon }
                      const start = waypoints[0]
                      if (!start) {
                        setWaypoints([p])
                        setPlan(null)
                        setCtxMenu(null)
                        message.success('已设为起点，再点地图添加终点')
                        return
                      }
                      const next = [start, p]
                      setWaypoints(next)
                      setCtxMenu(null)
                      planRoute(next)
                    }}
                  >
                    🔴 设为终点
                  </button>
                  <button
                    onClick={() => {
                      addWaypoint({ lat: ctxMenu.lat, lon: ctxMenu.lon })
                      setCtxMenu(null)
                    }}
                  >
                    ➕ 添加为路径点
                  </button>
                </>
              )}
            </div>
          )}
        </div>

        <div className="console-footerbar">
          {mode === 'static' ? (
            <Space size="large" wrap>
              <Text>
                <EnvironmentOutlined /> WGS84 {point.lat.toFixed(6)}, {point.lon.toFixed(6)}
              </Text>
              <Text type="secondary">海拔 {point.alt.toFixed(0)} m</Text>
              <Text type="secondary">静态定位 · 接收机位置固定</Text>
            </Space>
          ) : (
            <Space size="large" wrap>
              {waypoints.length > 0 && <Text>航点 {waypoints.length}</Text>}
              {segments.length > 0 && <Text>队列 {segments.length} 段</Text>}
              <Text type="secondary">
                {hasRoute
                  ? `${(routeDistance / 1000).toFixed(2)} km${
                      routeDuration ? ` · 预计运动 ${Math.round(routeDuration)} s` : ''
                    }${segments.length > 1 ? ' · 多段已拼接' : ''}`
                  : '至少添加 2 个点'}
              </Text>
              {(waypoints.length > 0 || plan) && (
                <Button size="small" icon={<DeleteOutlined />} onClick={() => { setWaypoints([]); setPlan(null) }}>
                  清空当前航点
                </Button>
              )}
              {waypoints.length > 1 && (
                <Button size="small" icon={<ThunderboltOutlined />} loading={planning} onClick={() => planRoute(waypoints)}>
                  重新规划
                </Button>
              )}
            </Space>
          )}
        </div>
      </div>

      <aside className="console-side">
        <Card size="small" className="console-card console-signal-card" styles={{ body: { padding: 12 } }}>
          <Space align="center" style={{ width: '100%', justifyContent: 'space-between' }}>
            <Space size={6}>
              <ExperimentOutlined style={{ color: '#1677ff' }} />
              <Text strong>{mode === 'static' ? '静态定位模拟' : '路径运动模拟'}</Text>
            </Space>
            <Tooltip
              title={
                <div style={{ fontSize: 12, lineHeight: 1.6 }}>
                  已实现：GPS L1 C/A/L1C/L2C/L5、Galileo E1/E5a/E5b、BeiDou
                  B1I/B1C/B2a/B2b/B3I、GLONASS G1 C/A（单系统；L1C/B1C/B2a/B2b
                  仅自检）；QZSS / NavIC 规划中。
                </div>
              }
            >
              <Tag color={signalImplemented ? 'blue' : 'orange'} style={{ marginInlineEnd: 0 }}>
                {signal}
              </Tag>
            </Tooltip>
          </Space>
          <div className="constellation-picker">
            {signalGroups.map((g) => {
              const active = g.system === activeSystem
              const current = active ? signal.slice(g.system.length + 1) : ''
              return (
                <button
                  key={g.system}
                  type="button"
                  className={`constellation-tile ${active ? 'active' : ''}`}
                  onClick={() => {
                    if (!active && g.signals[0]) {
                      changeSignal(`${g.system} ${g.signals[0].signal}`)
                    }
                  }}
                  title={active ? signal : `切换到 ${g.label}`}
                >
                  <span className="constellation-head">
                    <span className={`signal-dot ${g.dot}`} />
                    <span className="constellation-name">{g.label}</span>
                  </span>
                  <span className="constellation-signals">
                    {active ? current : `${g.signals.length} 个信号`}
                  </span>
                </button>
              )
            })}
          </div>
          <Select
            size="small"
            className="constellation-select"
            style={{ width: '100%', marginTop: 6 }}
            value={signal}
            onChange={changeSignal}
            options={(activeGroup?.signals ?? []).map((s) => {
              const key = `${s.system} ${s.signal}`
              const p = profiles[key]
              return {
                value: key,
                label: (
                  <Space size={6}>
                    <b>{s.signal}</b>
                    <span className="constellation-option-meta">
                      {p
                        ? `${(p.fs / 1e6).toFixed(3).replace(/\.?0+$/, '')} Msps · ${p.gain} dB`
                        : `${s.freq_mhz} MHz`}
                    </span>
                  </Space>
                ),
              }
            })}
          />
          <div className="signal-summary">
            <span>
              {effFsUsed / 1e6} Msps · {signalInfo?.freq_mhz ?? 1575.42} MHz ·{' '}
              {activeProfile?.modulation ?? signalInfo?.modulation ?? 'BPSK(1)'}
            </span>
            <Text type="secondary" style={{ fontSize: 11.5 }}>
              {effLoop ? '持续发射' : `${effDuration} s`} · C/N0 {effCn0} · gain {effGain} dB · 衰减{' '}
              {effAtten} dB
            </Text>
          </div>
          <div className="kv" style={{ marginTop: 4 }}>
            <span>星历</span>
            <b title={defaultEph ? defaultEph.filename : '未上传'}>
              {defaultEph ? defaultEph.filename : '未上传'}
            </b>
          </div>
          <Space style={{ width: '100%', justifyContent: 'space-between', marginTop: 4 }}>
            <Button
              size="small"
              type="link"
              style={{ paddingInline: 0 }}
              onClick={() => applyProfile(signal, true)}
              disabled={!activeProfile}
            >
              应用 {signal} 推荐参数
            </Button>
            <Space size={4}>
              <Button size="small" onClick={openDefaults}>
                快速默认
              </Button>
              <Button size="small" icon={<SettingOutlined />} onClick={() => setPage('settings')}>
                设置
              </Button>
            </Space>
          </Space>
          {profileApplied && (
            <Text type="success" style={{ fontSize: 11.5, display: 'block', marginTop: 2 }}>
              已自动套用：{profileApplied}
            </Text>
          )}
        </Card>

        <Card size="small" className="console-card side-tabs-card" styles={{ body: { padding: '2px 12px 8px' } }}>
          <Tabs
            size="small"
            activeKey={detailTab}
            onChange={(k) => setDetailTab(k as 'point' | 'time' | 'tune')}
            items={[
              {
                key: 'point',
                label: mode === 'static' ? '📍 定位点' : '🛣️ 运动',
                children: (
                  <div className="side-tab-body">
                    {mode === 'static' ? (
                      <Space direction="vertical" size={6} style={{ width: '100%' }}>
                        <Space style={{ width: '100%', justifyContent: 'space-between' }}>
                          <Text type="secondary" style={{ fontSize: 11.5 }}>
                            点击地图选点，或直接输入
                          </Text>
                          <Button
                            size="small"
                            icon={<AimOutlined />}
                            onClick={() => setStaticPoint({ ...DEFAULT_POINT })}
                          >
                            默认点
                          </Button>
                        </Space>
                        <InputNumber
                          size="small"
                          addonBefore="纬度"
                          min={-90}
                          max={90}
                          step={0.000001}
                          value={point.lat}
                          style={{ width: '100%' }}
                          onChange={(v) => setStaticPoint({ ...point, lat: v ?? point.lat })}
                        />
                        <InputNumber
                          size="small"
                          addonBefore="经度"
                          min={-180}
                          max={180}
                          step={0.000001}
                          value={point.lon}
                          style={{ width: '100%' }}
                          onChange={(v) => setStaticPoint({ ...point, lon: v ?? point.lon })}
                        />
                        <InputNumber
                          size="small"
                          addonBefore="海拔"
                          addonAfter="m"
                          min={-500}
                          max={20000}
                          step={1}
                          value={point.alt}
                          style={{ width: '100%' }}
                          onChange={(v) => setStaticPoint({ ...point, alt: v ?? point.alt })}
                        />
                        <Text type="secondary" style={{ fontSize: 11.5 }}>
                          右键地图可直接启动；当前点已同步到下方发射栏。
                        </Text>
                      </Space>
                    ) : (
                      <>
                        <div className="preset-grid">
                          {presets.map((p) => {
                            const meta = PRESET_META[p.id] ?? { label: p.name, emoji: '🚗' }
                            return (
                              <button
                                key={p.id}
                                className={`preset-btn ${preset === p.id ? 'active' : ''}`}
                                onClick={() => setPreset(p.id)}
                                title={`${meta.label} · ${p.target_speed_mps} m/s`}
                              >
                                <span className="preset-emoji">{meta.emoji}</span>
                                <span>{meta.label}</span>
                              </button>
                            )
                          })}
                        </div>
                        <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginTop: 6 }}>
                          当前预设目标速度{' '}
                          {presets.find((p) => p.id === preset)?.target_speed_mps ?? '—'} m/s，加减速由后端自动规划。
                        </Text>

                        <Collapse
                          ghost
                          size="small"
                          items={[
                            {
                              key: 'motion',
                              label: (
                                <Text type="secondary" style={{ fontSize: 11.5 }}>
                                  高级运动参数（速度 / 加减速 / 终点停留）
                                </Text>
                              ),
                              children: (
                                <Space direction="vertical" size={6} style={{ width: '100%' }}>
                                  <Row gutter={8}>
                                    <Col span={12}>
                                      <Text type="secondary" style={{ fontSize: 11 }}>
                                        目标速度 m/s
                                        {motionSpeed != null
                                          ? `（${(motionSpeed * 3.6).toFixed(0)} km/h）`
                                          : ''}
                                      </Text>
                                      <InputNumber
                                        size="small"
                                        min={0.2}
                                        max={100}
                                        step={0.5}
                                        style={{ width: '100%' }}
                                        value={motionSpeed}
                                        placeholder={`预设 ${presets.find((p) => p.id === preset)?.target_speed_mps ?? ''}`}
                                        onChange={(v) => setMotionSpeed(v ?? null)}
                                      />
                                    </Col>
                                    <Col span={12}>
                                      <Text type="secondary" style={{ fontSize: 11 }}>
                                        终点停留 s
                                      </Text>
                                      <InputNumber
                                        size="small"
                                        min={0}
                                        max={3600}
                                        step={5}
                                        style={{ width: '100%' }}
                                        value={stopAtEnd}
                                        placeholder="0"
                                        onChange={(v) => setStopAtEnd(v ?? null)}
                                      />
                                    </Col>
                                  </Row>
                                  <Row gutter={8}>
                                    <Col span={12}>
                                      <Text type="secondary" style={{ fontSize: 11 }}>
                                        加速度 m/s²
                                      </Text>
                                      <InputNumber
                                        size="small"
                                        min={0.1}
                                        max={10}
                                        step={0.1}
                                        style={{ width: '100%' }}
                                        value={motionAccel}
                                        placeholder={`预设 ${presets.find((p) => p.id === preset)?.accel_mps2 ?? ''}`}
                                        onChange={(v) => setMotionAccel(v ?? null)}
                                      />
                                    </Col>
                                    <Col span={12}>
                                      <Text type="secondary" style={{ fontSize: 11 }}>
                                        减速度 m/s²
                                      </Text>
                                      <InputNumber
                                        size="small"
                                        min={0.1}
                                        max={10}
                                        step={0.1}
                                        style={{ width: '100%' }}
                                        value={motionDecel}
                                        placeholder={`预设 ${presets.find((p) => p.id === preset)?.decel_mps2 ?? ''}`}
                                        onChange={(v) => setMotionDecel(v ?? null)}
                                      />
                                    </Col>
                                  </Row>
                                  <Button
                                    size="small"
                                    onClick={() => {
                                      setMotionSpeed(null)
                                      setMotionAccel(null)
                                      setMotionDecel(null)
                                      setStopAtEnd(null)
                                    }}
                                  >
                                    按预设重置
                                  </Button>
                                </Space>
                              ),
                            },
                          ]}
                        />

                        <Divider style={{ margin: '8px 0 6px' }} />
                        <Space style={{ width: '100%', justifyContent: 'space-between' }}>
                          <Text strong>
                            路径队列{segments.length > 0 ? ` · ${segments.length} 段` : ''}
                          </Text>
                          <Space size={4}>
                            <Button
                              size="small"
                              icon={<FolderOpenOutlined />}
                              onClick={() => {
                                getRoutes().then(setRoutes).catch(() => setRoutes([]))
                                setLoadRouteOpen(true)
                              }}
                            >
                              已存
                            </Button>
                            <Button
                              size="small"
                              icon={<SaveOutlined />}
                              disabled={!hasRoute}
                              onClick={() => setSaveQueueOpen(true)}
                            >
                              保存
                            </Button>
                          </Space>
                        </Space>

                        {segments.length === 0 ? (
                          <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginTop: 6 }}>
                            地图点两下自动规划，右键可设置起点/终点；规划好点「加入队列」可拼接多段路径。
                          </Text>
                        ) : (
                          <div className="queue-list">
                            {queue.map((seg, i) => (
                              <div key={seg.id} className="queue-row">
                                <Tag color={QUEUE_COLORS[i % QUEUE_COLORS.length]}>{i + 1}</Tag>
                                <span className="queue-meta">
                                  <b>{(seg.distance_m / 1000).toFixed(2)} km</b>
                                  <br />
                                  {seg.start.lat.toFixed(4)}, {seg.start.lon.toFixed(4)} →{' '}
                                  {seg.end.lat.toFixed(4)}, {seg.end.lon.toFixed(4)}
                                </span>
                                <div className="queue-motion">
                                  <InputNumber
                                    size="small"
                                    min={0.2}
                                    max={100}
                                    step={0.5}
                                    style={{ width: 64 }}
                                    value={seg.speed_mps}
                                    placeholder="速度"
                                    onChange={(v) =>
                                      updateQueueSegment(seg.id, {
                                        speed_mps: v == null ? undefined : Number(v),
                                      })
                                    }
                                  />
                                  <InputNumber
                                    size="small"
                                    min={0}
                                    max={3600}
                                    step={5}
                                    style={{ width: 58 }}
                                    value={seg.stop_s}
                                    placeholder="停 s"
                                    onChange={(v) =>
                                      updateQueueSegment(seg.id, {
                                        stop_s: v == null ? undefined : Number(v),
                                      })
                                    }
                                  />
                                </div>
                                <Space size={0}>
                                  <Button
                                    type="text"
                                    size="small"
                                    icon={<ArrowUpOutlined />}
                                    disabled={i === 0}
                                    onClick={() => moveQueueSegment(i, -1)}
                                  />
                                  <Button
                                    type="text"
                                    size="small"
                                    icon={<ArrowDownOutlined />}
                                    disabled={i === queue.length - 1}
                                    onClick={() => moveQueueSegment(i, 1)}
                                  />
                                  <Button
                                    type="text"
                                    size="small"
                                    danger
                                    icon={<DeleteOutlined />}
                                    onClick={() => removeQueueSegment(seg.id)}
                                  />
                                </Space>
                              </div>
                            ))}
                            {currentSegment && (
                              <div className="queue-row queue-row-current">
                                <Tag color="cyan">新</Tag>
                                <span className="queue-meta">
                                  <b>{(currentSegment.distance_m / 1000).toFixed(2)} km</b>
                                  <br />
                                  待加入队列
                                </span>
                                <Button
                                  size="small"
                                  type="primary"
                                  ghost
                                  icon={<PlusOutlined />}
                                  onClick={addCurrentToQueue}
                                >
                                  加入
                                </Button>
                              </div>
                            )}
                          </div>
                        )}

                        {segments.length > 0 && (
                          <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                            每段可单独设置速度（m/s）和停留（s）；留空使用运动预设。
                          </Text>
                        )}

                        {queue.length > 0 && (
                          <Button
                            size="small"
                            danger
                            icon={<DeleteOutlined />}
                            style={{ marginTop: 6 }}
                            onClick={clearQueue}
                          >
                            清空路径队列
                          </Button>
                        )}

                        {queue.length === 0 && waypoints.length > 0 && (
                          <div className="waypoint-list">
                            {waypoints.map((w, i) => (
                              <div key={`${w.lat}-${w.lon}-${i}`} className="waypoint-row">
                                <Tag color="blue">{i + 1}</Tag>
                                <span>
                                  {w.lat.toFixed(5)}, {w.lon.toFixed(5)}
                                </span>
                                <Button
                                  type="text"
                                  size="small"
                                  danger
                                  icon={<DeleteOutlined />}
                                  onClick={() => removeWaypoint(i)}
                                />
                              </div>
                            ))}
                          </div>
                        )}
                      </>
                    )}
                  </div>
                ),
              },
              {
                key: 'time',
                label: '🕒 仿真时间',
                children: (
                  <div className="side-tab-body">
                    <Space style={{ width: '100%', justifyContent: 'space-between' }}>
                      <Text type="secondary" style={{ fontSize: 11.5 }}>
                        写入导航电文的时间
                      </Text>
                      <Tag color="geekblue" style={{ marginInlineEnd: 0 }}>
                        终端定位会显示该时间
                      </Tag>
                    </Space>
                    <Segmented
                      block
                      size="small"
                      style={{ marginTop: 6 }}
                      value={startMode}
                      onChange={(v) => {
                        const next = v as 'now' | 'ephemeris' | 'custom'
                        setStartMode(next)
                        if (next === 'custom' && !customStart) {
                          setCustomStart(toLocalInput(new Date().toISOString(), tzOffset))
                        }
                      }}
                      options={[
                        { label: '当前时间', value: 'now' },
                        { label: '星历中点', value: 'ephemeris', disabled: !ephMid },
                        { label: '自定义', value: 'custom' },
                      ]}
                    />
                    {startMode === 'custom' && (
                      <Input
                        type="datetime-local"
                        step="1"
                        size="small"
                        style={{ width: '100%', marginTop: 6 }}
                        value={customStart}
                        onChange={(e) => setCustomStart(e.target.value)}
                      />
                    )}
                    <div className="time-grid">
                      <div>
                        <span>本地 {fmtOffsetLabel(tzOffset)}</span>
                        <b>{fmtOffset(timeScales?.utc ?? startIso, tzOffset)}</b>
                      </div>
                      <div>
                        <span>UTC</span>
                        <b>{fmtUtc(timeScales?.utc ?? startIso)}</b>
                      </div>
                      <div>
                        <span>GPS</span>
                        <b>
                          W{timeScales?.gps.week ?? '—'} ·{' '}
                          {timeScales ? fmtTow(timeScales.gps.tow) : '—'}
                        </b>
                      </div>
                      <div>
                        <span>Galileo</span>
                        <b>
                          W{timeScales?.galileo.week ?? '—'} ·{' '}
                          {timeScales ? fmtTow(timeScales.galileo.tow) : '—'}
                        </b>
                      </div>
                      <div>
                        <span>BeiDou</span>
                        <b>
                          W{timeScales?.bds.week ?? '—'} ·{' '}
                          {timeScales ? fmtTow(timeScales.bds.tow) : '—'}
                        </b>
                      </div>
                    </div>
                    <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 6 }}>
                      GPS/Galileo 与 UTC 相差 {timeScales?.leap_seconds ?? 18} s，BDT 比 GPS 慢 14 s。
                    </Text>
                    {defaultEph?.first_epoch && defaultEph?.last_epoch && (
                      <Text
                        type={startWithinEph ? 'secondary' : 'danger'}
                        style={{ fontSize: 11, display: 'block', marginTop: 3 }}
                      >
                        星历有效期（{fmtOffsetLabel(tzOffset)}）：{' '}
                        {fmtOffset(defaultEph.first_epoch, tzOffset)} ～{' '}
                        {fmtOffset(defaultEph.last_epoch, tzOffset)}
                        {!startWithinEph &&
                          '；超出范围时用最新星历外推到目标时刻，外推轨道精度有限'}
                      </Text>
                    )}
                    {startMode === 'custom' && !startIso && (
                      <Text type="danger" style={{ fontSize: 12 }}>
                        请选择有效的自定义时间
                      </Text>
                    )}
                  </div>
                ),
              },
              {
                key: 'tune',
                label: '🎚 微调',
                children: (
                  <div className="side-tab-body">
                    <div>
                      <Text type="secondary">C/N0（{effCn0} dB-Hz）</Text>
                      <Slider
                        min={25}
                        max={55}
                        value={effCn0}
                        onChange={(v) => setCn0(v)}
                        tooltip={{ formatter: (v) => `${v} dB-Hz` }}
                      />
                    </div>
                    <div>
                      <Text type="secondary">发射增益（{effGain} dB，B210 范围 0–89.75）</Text>
                      <Slider
                        min={0}
                        max={89.75}
                        step={0.25}
                        value={effGain}
                        onChange={(v) => setGain(v)}
                      />
                    </div>
                    <div>
                      <Text type="secondary">
                        数字衰减（{effAtten} dB；先用 0，手机饱和/过近时再增加）
                      </Text>
                      <Slider min={0} max={80} value={effAtten} onChange={(v) => setAtten(v)} />
                    </div>
                    <Button
                      block
                      size="small"
                      onClick={() => applyProfile(signal, true)}
                      disabled={!activeProfile}
                    >
                      恢复 {signal} 推荐参数
                    </Button>
                    <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 6 }}>
                      这些值只影响本次任务；长期默认值在「快速默认」里改。
                    </Text>
                    {status?.warnings?.length ? (
                      <div className="side-warnings">
                        {status.warnings.map((w) => (
                          <Text key={w} type="secondary" style={{ fontSize: 11.5 }}>
                            ⚠ {w}
                          </Text>
                        ))}
                      </div>
                    ) : null}
                  </div>
                ),
              },
            ]}
          />
        </Card>

        <Card size="small" className="console-card console-launch console-dock" styles={{ body: { padding: 12 } }}>
          <Space direction="vertical" size={8} style={{ width: '100%' }}>
            <Row gutter={8} align="middle" wrap={false}>
              <Col flex="auto">
                <Space size={6}>
                  <Tooltip
                    title={
                      effLoop
                        ? mode === 'route' && routeDuration
                          ? `路线开始先原地保持约 ${Math.round(effRouteHold)} s（便于手机冷启动锁定），随后运动约 ${Math.round(routeDuration)} s；到终点后原地保持，继续发射，直到点「停止」。`
                          : '每 180 s 流式生成一段并接续发射，GPS 时间连续；点「停止」结束。'
                        : '关闭后按设定的发射时长生成并发射一次。'
                    }
                  >
                    <Text strong style={{ cursor: 'help' }}>
                      持续发射
                    </Text>
                  </Tooltip>
                  <Tag color={effLoop ? 'green' : 'default'} style={{ marginInlineEnd: 0 }}>
                    {effLoop ? '直到停止' : '定时'}
                  </Tag>
                </Space>
              </Col>
              <Col>
                <Switch checked={effLoop} onChange={setLoop} size="small" />
              </Col>
              <Col>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  立即发射
                </Text>
              </Col>
              <Col>
                <Switch checked={txAfterGenerate} onChange={setTxAfterGenerate} size="small" />
              </Col>
            </Row>

            {!effLoop && (
              <Space style={{ width: '100%', justifyContent: 'space-between' }} size={6}>
                <Text type="secondary" style={{ fontSize: 12, whiteSpace: 'nowrap' }}>
                  时长
                </Text>
                <Segmented
                  block
                  size="small"
                  style={{ flex: 1 }}
                  value={effDuration}
                  onChange={(v) => setDuration(Number(v))}
                  options={DURATIONS.map((d) => ({ label: `${d}s`, value: d }))}
                />
              </Space>
            )}
            {!effLoop && mode === 'route' && routeDuration ? (
              <Space style={{ width: '100%', justifyContent: 'space-between' }}>
                <Text type="secondary" style={{ fontSize: 11.5 }}>
                  按路线/运动方式约需 {Math.round(routeDuration)} s
                </Text>
                <Button
                  size="small"
                  onClick={() =>
                    setDuration(Math.min(600, Math.max(10, Math.ceil(routeDuration / 10) * 10)))
                  }
                >
                  设为路线时长
                </Button>
              </Space>
            ) : null}

            {running ? (
              <>
                <div className="launch-state">
                  <Space>
                    {sessionState === 'transmitting' && <span className="live-dot" />}
                    <Text strong>{st.text}</Text>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {session?.message}
                    </Text>
                  </Space>
                </div>
                {sessionState === 'transmitting' ? (
                  isLive ? (
                    <>
                      <Progress percent={100} showInfo={false} status="active" strokeColor="#52c41a" />
                      <Text type="secondary" style={{ fontSize: 11.5 }}>
                        持续发射 {txElapsed.toFixed(1)} s · 已生成 {session?.chunks_generated ?? 0} 段
                        {session?.sim_start
                          ? ` · 仿真 ${fmtOffset(session.sim_start, tzOffset)} ${fmtOffsetLabel(tzOffset)}`
                          : ''}
                        {session?.cn0 != null ? ` · C/N0 ${session.cn0}` : ''}
                        {session?.gain != null ? ` · gain ${session.gain} dB` : ''}
                        {session?.atten_db != null ? ` · 衰减 ${session.atten_db} dB` : ''}
                        {prebufferElapsed > 0 ? ` · 首段预生成 ${prebufferElapsed.toFixed(0)} s` : ''}
                      </Text>
                    </>
                  ) : (
                    <>
                      <Progress percent={txPct} status="active" strokeColor="#52c41a" />
                      <Text type="secondary" style={{ fontSize: 11.5 }}>
                        已发射 {txElapsed.toFixed(1)} s / {txDuration} s
                        {genElapsed > 0 ? ` · 生成用时 ${genElapsed.toFixed(0)} s` : ''}
                      </Text>
                    </>
                  )
                ) : (
                  <>
                    <Progress percent={progressPct} status="active" />
                    <Text type="secondary" style={{ fontSize: 11.5 }}>
                      生成 IQ{genElapsed > 0 ? ` · 已用 ${genElapsed.toFixed(0)} s` : ''}
                      （生成完成后才开始发射）
                    </Text>
                  </>
                )}
                <Button block danger icon={<PauseCircleOutlined />} onClick={stopSim}>
                  停止
                </Button>
              </>
            ) : (
              <Button
                block
                type="primary"
                size="large"
                className="launch-btn"
                icon={<PlayCircleFilled />}
                loading={starting}
                onClick={() => startSim()}
                disabled={
                  (mode === 'route' && !hasRoute) || (startMode === 'custom' && !startIso)
                }
              >
                {effLoop ? '开始持续模拟' : '开始模拟'}
              </Button>
            )}

            {session && !running && (sessionState === 'done' || sessionState === 'ready' || sessionState === 'failed' || sessionState === 'stopped') && (
              <div className={`last-result ${sessionState}`}>
                <Space direction="vertical" size={2} style={{ width: '100%' }}>
                  <Space style={{ justifyContent: 'space-between', width: '100%' }}>
                    <Text strong>{session.message}</Text>
                    <Tag color={st.color}>{st.text}</Tag>
                  </Space>
                  <Text type="secondary" style={{ fontSize: 11.5 }}>
                    {session.live
                      ? `持续任务 · 共 ${session.chunks_generated ?? 0} 段`
                      : `任务 ${session.job_id}`}{' '}
                    · 模式 {session.mode === 'static' ? '静态定位' : '路径运动'}
                    {session.artifacts?.length ? ` · ${session.artifacts.length} 个产物` : ''}
                    {!session.live && genElapsed > 0 ? ` · 生成 ${genElapsed.toFixed(0)} s` : ''}
                  </Text>
                  {session.job_error && <Text type="danger">{session.job_error}</Text>}
                </Space>
              </div>
            )}

            {notice && <Text type="warning">{notice}</Text>}
          </Space>
        </Card>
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
                    { value: 4_092_000, label: '4.092 Msps（BeiDou B1I）' },
                    { value: 5_000_000, label: '5 Msps' },
                    { value: 10_000_000, label: '10 Msps（GLONASS G1）' },
                    { value: 20_460_000, label: '20.46 Msps（GPS L5 / B1C / B2a / B2b / B3I / Galileo E5a/E5b）' },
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
            {segments.length} 段 · {(combinedDistance / 1000).toFixed(2)} km ·
            保存后可在「已存」里重新加载。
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
              <button key={route.id} className="route-pick-row" onClick={() => loadRoute(route)}>
                <span className="route-pick-name">{route.name ?? route.id}</span>
                <span className="route-pick-meta">
                  {(route.distance_m / 1000).toFixed(2)} km ·{' '}
                  {Math.max(1, Math.round(route.duration_s / 60))} min
                </span>
              </button>
            ))
          )}
        </div>
      </Modal>
    </div>
  )
}

function MapEvents({
  crs,
  onPick,
}: {
  crs: 'WGS84' | 'GCJ02' | 'BD09'
  onPick: (
    p: Waypoint,
    ctx?: { x: number; y: number; lat: number; lon: number },
  ) => void
}) {
  useMapEvents({
    click(e) {
      const wgs = toWgs84(e.latlng.lat, e.latlng.lng, crs)
      onPick({ lat: wgs.lat, lon: wgs.lon })
    },
    contextmenu(e) {
      e.originalEvent.preventDefault()
      const wgs = toWgs84(e.latlng.lat, e.latlng.lng, crs)
      onPick(
        { lat: wgs.lat, lon: wgs.lon },
        { x: e.containerPoint.x + 8, y: e.containerPoint.y + 8, lat: wgs.lat, lon: wgs.lon },
      )
    },
  })
  return null
}
