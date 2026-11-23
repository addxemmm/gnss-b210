import { useEffect, useMemo, useRef, useState } from 'react'
import {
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
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd'
import {
  AimOutlined,
  ControlOutlined,
  DeleteOutlined,
  EnvironmentOutlined,
  ExperimentOutlined,
  PauseCircleOutlined,
  PlayCircleFilled,
  ReloadOutlined,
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
  getGnssCapabilities,
  getMotionPresets,
  getQuickStatus,
  previewMotion,
  saveQuickDefaults,
  startQuickSim,
  stopQuickSim,
  type GnssCapabilities,
  type MotionPreset,
  type QuickDefaults,
  type QuickSession,
  type QuickStatus,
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

function fmtUtc(iso: string | null | undefined): string {
  if (!iso) return '—'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  return d.toISOString().slice(0, 19).replace('T', ' ') + ' UTC'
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
  const [planning, setPlanning] = useState(false)
  const [preset, setPreset] = useState('car_city')
  const [signal, setSignal] = useState(IMPLEMENTED_SIGNAL)
  const [duration, setDuration] = useState<number | null>(null)
  const [loop, setLoop] = useState<boolean | null>(null)
  const [routeDuration, setRouteDuration] = useState<number | null>(null)
  const [cn0, setCn0] = useState<number | null>(null)
  const [gain, setGain] = useState<number | null>(null)
  const [atten, setAtten] = useState<number | null>(null)
  const [txAfterGenerate, setTxAfterGenerate] = useState(true)
  const [starting, setStarting] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const [defaultsOpen, setDefaultsOpen] = useState(false)
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; lat: number; lon: number } | null>(
    null,
  )
  const [form] = Form.useForm<QuickDefaults>()
  const planSeq = useRef(0)

  const staticPoint = useAppStore((s) => s.staticPoint)
  const setStaticPoint = useAppStore((s) => s.setStaticPoint)
  const point = staticPoint ?? DEFAULT_POINT

  const session: QuickSession | null = status?.session ?? null
  const sessionState = session?.state
  const running = ['queued', 'generating', 'starting_tx', 'transmitting'].includes(
    sessionState ?? '',
  )
  const clock = useClock(sessionState === 'transmitting')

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

  const fitPositions = useMemo(
    () =>
      displayRoute.length > 1
        ? displayRoute
        : displayWaypoints.map((p) => [p.lat, p.lon] as [number, number]),
    [displayRoute, displayWaypoints],
  )

  const defaults = status?.defaults
  const effDuration = duration ?? defaults?.defaults.duration_s ?? 90
  const effCn0 = cn0 ?? defaults?.defaults.cn0 ?? 45
  const effGain = gain ?? defaults?.defaults.gain ?? 20
  const effAtten = atten ?? defaults?.defaults.atten_db ?? 0
  const effLoop = loop ?? defaults?.defaults.loop ?? true
  const effFs = defaults?.defaults.fs ?? 2_500_000
  const defaultEph = defaults?.ephemeris
  const signalStart = defaults?.start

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
  }, [])

  // Expected motion duration for the current route + preset.
  useEffect(() => {
    if (!plan || plan.geometry.coordinates.length < 2) {
      setRouteDuration(null)
      return
    }
    let cancelled = false
    previewMotion({
      geometry: plan.geometry,
      profile: { preset },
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
  }, [plan, preset, point.alt])

  const signalOptions = useMemo(() => {
    const signals = caps?.signals ?? []
    const order = ['GPS', 'Galileo', 'BeiDou', 'GLONASS', 'SBAS', 'QZSS', 'NavIC']
    return order
      .map((system) => ({
        label: system,
        options: signals
          .filter((s) => s.system === system)
          .map((s) => ({
            value: `${s.system} ${s.signal}`,
            label: `${s.signal} · ${s.freq_mhz} MHz${s.status === 'implemented' ? '' : '（规划中）'}`,
            disabled: s.status !== 'implemented',
          })),
      }))
      .filter((g) => g.options.length > 0)
  }, [caps])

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

  const startSim = async (overridePoint?: { lat: number; lon: number; alt?: number }) => {
    const payloadMode: SceneMode = overridePoint ? 'static' : mode
    if (payloadMode === 'route') {
      if (waypoints.length < 2) {
        message.warning('路径模式至少需要两个点：先在地图上点两下')
        return
      }
    }
    const target =
      payloadMode === 'route'
        ? { lat: waypoints[0].lat, lon: waypoints[0].lon, alt: waypoints[0].alt ?? point.alt }
        : overridePoint ?? point
    const payload = {
      mode: payloadMode,
      signal,
      lat: target.lat,
      lon: target.lon,
      alt: target.alt ?? point.alt ?? 10,
      preset,
      duration_s: effDuration,
      cn0: effCn0,
      gain: effGain,
      atten_db: effAtten,
      tx: txAfterGenerate,
      loop: payloadMode === 'static' || payloadMode === 'route' ? effLoop : false,
      geometry:
        payloadMode === 'route'
          ? plan?.geometry ?? straightGeometry(waypoints)
          : null,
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

  const routeDistance = plan?.distance_m ?? 0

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
                <button
                  onClick={() => {
                    addWaypoint({ lat: ctxMenu.lat, lon: ctxMenu.lon })
                    setCtxMenu(null)
                  }}
                >
                  ➕ 添加为路径点
                </button>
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
              <Text>航点 {waypoints.length}</Text>
              <Text type="secondary">
                {plan
                  ? `${(routeDistance / 1000).toFixed(2)} km · ${Math.round(plan.duration_s / 60)} min · ${plan.provider}${
                      routeDuration ? ` · 预计运动 ${Math.round(routeDuration)} s` : ''
                    }`
                  : '至少添加 2 个点'}
              </Text>
              {waypoints.length > 0 && (
                <Button size="small" icon={<DeleteOutlined />} onClick={() => { setWaypoints([]); setPlan(null) }}>
                  清空航点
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
        <Card size="small" className="console-card" styles={{ body: { padding: 14 } }}>
          <Space align="center" style={{ width: '100%', justifyContent: 'space-between' }}>
            <Space>
              <ExperimentOutlined style={{ color: '#1677ff' }} />
              <Text strong>{mode === 'static' ? '静态定位模拟' : '路径运动模拟'}</Text>
            </Space>
            <Tag color={signal === IMPLEMENTED_SIGNAL ? 'blue' : 'orange'}>{signal}</Tag>
          </Space>
          <Divider style={{ margin: '10px 0' }} />
          <Space direction="vertical" size={6} style={{ width: '100%' }}>
            <div className="kv">
              <span>GNSS 方式</span>
              <Select
                size="small"
                value={signal}
                onChange={(v) => setSignal(v)}
                options={signalOptions}
                style={{ width: 196 }}
                popupMatchSelectWidth={false}
                title="目前仅 GPS L1 C/A 已实现，其余为规划中"
              />
            </div>
            <div className="kv">
              <span>信号</span>
              <b>{effFs / 1e6} Msps · 1575.42 MHz · BPSK(1)</b>
            </div>
            <div className="kv">
              <span>信号时间</span>
              <b>{fmtUtc(signalStart)}</b>
            </div>
            <div className="kv">
              <span>星历</span>
              <b>{defaultEph ? defaultEph.filename : '未上传'}</b>
            </div>
            <div className="kv">
              <span>默认参数</span>
              <b>{effLoop ? '持续发射' : `${effDuration} s`} · C/N0 {effCn0} · gain {effGain} dB · 衰减 {effAtten} dB</b>
            </div>
          </Space>
          <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginTop: 6 }}>
            已实现：GPS L1 C/A；Galileo / BeiDou / GLONASS / QZSS / NavIC 规划中。
          </Text>
          <Button
            block
            size="small"
            style={{ marginTop: 10 }}
            icon={<SettingOutlined />}
            onClick={openDefaults}
          >
            默认参数（只需配置一次）
          </Button>
        </Card>

        <Card size="small" className="console-card" styles={{ body: { padding: 14 } }}>
          <Space style={{ width: '100%', justifyContent: 'space-between' }}>
            <Text strong>{mode === 'static' ? '定位点' : '运动类型'}</Text>
            {mode === 'static' && (
              <Button
                size="small"
                icon={<AimOutlined />}
                onClick={() => setStaticPoint({ ...DEFAULT_POINT })}
              >
                默认点
              </Button>
            )}
          </Space>

          {mode === 'static' ? (
            <Space direction="vertical" size={8} style={{ width: '100%', marginTop: 10 }}>
              <InputNumber
                addonBefore="纬度"
                min={-90}
                max={90}
                step={0.000001}
                value={point.lat}
                style={{ width: '100%' }}
                onChange={(v) => setStaticPoint({ ...point, lat: v ?? point.lat })}
              />
              <InputNumber
                addonBefore="经度"
                min={-180}
                max={180}
                step={0.000001}
                value={point.lon}
                style={{ width: '100%' }}
                onChange={(v) => setStaticPoint({ ...point, lon: v ?? point.lon })}
              />
              <InputNumber
                addonBefore="海拔"
                addonAfter="m"
                min={-500}
                max={20000}
                step={1}
                value={point.alt}
                style={{ width: '100%' }}
                onChange={(v) => setStaticPoint({ ...point, alt: v ?? point.alt })}
              />
              <Text type="secondary" style={{ fontSize: 12 }}>
                点击地图任意位置即可快速选点；右键可直接启动。
              </Text>
            </Space>
          ) : (
            <>
              <div className="preset-grid" style={{ marginTop: 10 }}>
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
              <Text type="secondary" style={{ fontSize: 12, display: 'block', marginTop: 8 }}>
                当前预设目标速度{' '}
                {presets.find((p) => p.id === preset)?.target_speed_mps ?? '—'} m/s，加减速由后端自动规划。
              </Text>
              {waypoints.length > 0 && (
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
        </Card>

        <Card size="small" className="console-card console-launch" styles={{ body: { padding: 14 } }}>
          <Space direction="vertical" size={10} style={{ width: '100%' }}>
            <Space style={{ width: '100%', justifyContent: 'space-between' }}>
              <Space>
                <Text strong>持续发射</Text>
                <Tag color={effLoop ? 'green' : 'default'}>{effLoop ? '直到停止' : '定时'}</Tag>
              </Space>
              <Switch checked={effLoop} onChange={setLoop} size="small" />
            </Space>
            {effLoop ? (
              <div className="live-note">
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {mode === 'route' && routeDuration
                    ? `路线运动约 ${Math.round(routeDuration)} s；到终点后原地保持，继续发射，直到点「停止」。`
                    : '每 60 s 流式生成一段并接续发射，GPS 时间连续；点「停止」结束。'}
                </Text>
              </div>
            ) : (
              <>
                <Text strong>发射时长</Text>
                <Segmented
                  block
                  value={effDuration}
                  onChange={(v) => setDuration(Number(v))}
                  options={DURATIONS.map((d) => ({ label: `${d}s`, value: d }))}
                />
                {mode === 'route' && routeDuration ? (
                  <Space style={{ width: '100%', justifyContent: 'space-between' }}>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      按路线/运动方式约需 {Math.round(routeDuration)} s
                    </Text>
                    <Button
                      size="small"
                      onClick={() =>
                        setDuration(
                          Math.min(600, Math.max(10, Math.ceil(routeDuration / 10) * 10)),
                        )
                      }
                    >
                      设为路线时长
                    </Button>
                  </Space>
                ) : null}
              </>
            )}
            <Space style={{ width: '100%', justifyContent: 'space-between' }}>
              <Text type="secondary">生成后立即发射</Text>
              <Switch checked={txAfterGenerate} onChange={setTxAfterGenerate} size="small" />
            </Space>

            {running ? (
              <>
                <div className="launch-state">
                  <Space>
                    {sessionState === 'transmitting' && <span className="live-dot" />}
                    <Text strong>{st.text}</Text>
                    <Text type="secondary">{session?.message}</Text>
                  </Space>
                </div>
                {sessionState === 'transmitting' ? (
                  isLive ? (
                    <>
                      <Progress percent={100} showInfo={false} status="active" strokeColor="#52c41a" />
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        持续发射 {txElapsed.toFixed(1)} s · 已生成 {session?.chunks_generated ?? 0} 段
                        {prebufferElapsed > 0 ? ` · 首段预生成 ${prebufferElapsed.toFixed(0)} s` : ''}
                      </Text>
                    </>
                  ) : (
                    <>
                      <Progress percent={txPct} status="active" strokeColor="#52c41a" />
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        已发射 {txElapsed.toFixed(1)} s / {txDuration} s
                        {genElapsed > 0 ? ` · 生成用时 ${genElapsed.toFixed(0)} s` : ''}
                      </Text>
                    </>
                  )
                ) : (
                  <>
                    <Progress percent={progressPct} status="active" />
                    <Text type="secondary" style={{ fontSize: 12 }}>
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
                disabled={mode === 'route' && waypoints.length < 2}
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
                  <Text type="secondary" style={{ fontSize: 12 }}>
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

        <Card size="small" className="console-card" styles={{ body: { padding: 14 } }}>
          <Collapse
            ghost
            size="small"
            items={[
              {
                key: 'adv',
                label: (
                  <Space>
                    <ControlOutlined />
                    <span>本次任务微调</span>
                  </Space>
                ),
                children: (
                  <Space direction="vertical" size={8} style={{ width: '100%' }}>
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
                      <Slider min={0} max={89.75} step={0.25} value={effGain} onChange={(v) => setGain(v)} />
                    </div>
                    <div>
                      <Text type="secondary">
                        数字衰减（{effAtten} dB，手机贴近测试建议 40–60）
                      </Text>
                      <Slider min={0} max={80} value={effAtten} onChange={(v) => setAtten(v)} />
                    </div>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      这些值只影响本次任务；长期默认值在「默认参数」里改。
                    </Text>
                  </Space>
                ),
              },
            ]}
          />
        </Card>

        <Card size="small" className="console-card console-tip" styles={{ body: { padding: 14 } }}>
          <Space direction="vertical" size={4}>
            <Text strong>三步完成</Text>
            <Text type="secondary">1. 选静态点或在地图上画路径</Text>
            <Text type="secondary">2. 选运动类型 / 持续方式 / GNSS 方式</Text>
            <Text type="secondary">3. 点「开始持续模拟」，后台边生成边发射</Text>
          </Space>
        </Card>

        {status?.warnings?.length ? (
          <Card size="small" className="console-card" styles={{ body: { padding: 14 } }}>
            <Space direction="vertical" size={4}>
              {status.warnings.map((w) => (
                <Text key={w} type="secondary" style={{ fontSize: 12 }}>
                  ⚠ {w}
                </Text>
              ))}
            </Space>
          </Card>
        ) : null}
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
                    { value: 2_500_000, label: '2.5 Msps（推荐，匹配 gps-sdr-sim）' },
                    { value: 5_000_000, label: '5 Msps' },
                    { value: 10_000_000, label: '10 Msps' },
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
              <Form.Item name="atten_db" label="数字衰减 dB（手机贴太近才用）">
                <InputNumber min={0} max={90} style={{ width: '100%' }} />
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
