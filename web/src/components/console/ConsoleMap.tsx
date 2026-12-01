import { useEffect, useMemo, useRef, useState } from 'react'
import { AutoComplete, Button, Input, Segmented, Select, Space, Tag, Typography, message } from 'antd'
import {
  AimOutlined,
  DeleteOutlined,
  EnvironmentOutlined,
  FlagOutlined,
  NodeIndexOutlined,
  PlayCircleFilled,
  PlusOutlined,
  SearchOutlined,
  ThunderboltOutlined,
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
import { MAP_PROVIDERS, providerById, type MapProviderId } from '../../lib/mapProviders'
import { fromWgs84, toWgs84, type Crs, type LatLon } from '../../lib/coords'
import { sampleTrack } from '../../lib/geo'
import { geocode, type GeoResult } from '../../lib/api'

const { Text } = Typography

export type Waypoint = LatLon & { alt?: number }
export type SceneMode = 'static' | 'route'

export type RoutePlan = {
  geometry: { type: 'LineString'; coordinates: [number, number][] }
  distance_m: number
  duration_s: number
  provider: string
  warning?: string
}

export type QueueSegment = {
  id: string
  geometry: RoutePlan['geometry']
  distance_m: number
  duration_s: number
  start: Waypoint
  end: Waypoint
  speed_mps?: number
  stop_s?: number
}

export type LiveTrackPoint = {
  t: number
  lat: number
  lon: number
  alt: number
  speed_mps: number
}

const QUEUE_COLORS = ['#1677ff', '#13c2c2', '#722ed1', '#eb2f96', '#fa8c16', '#52c41a']

export type ConsoleMapProps = {
  mode: SceneMode
  providerId: MapProviderId
  point: { lat: number; lon: number; alt: number }
  waypoints: Waypoint[]
  plan: RoutePlan | null
  queue: QueueSegment[]
  segmentsCount: number
  routeDistance: number
  routeDuration: number | null
  planning: boolean
  effLoop: boolean
  effDuration: number
  liveActive?: boolean
  liveTrack?: LiveTrackPoint[]
  liveElapsed?: number | null
  liveHold?: number
  onChangeMode: (mode: SceneMode) => void
  onChangeProvider: (id: MapProviderId) => void
  onSetStaticPoint: (p: { lat: number; lon: number; alt: number }) => void
  onAddWaypoint: (p: Waypoint) => void
  onSetWaypointsAndPlan: (pts: Waypoint[], planNow: boolean) => void
  onClearCurrentRoute: () => void
  onReplan: () => void
  onStartStaticAt: (p: { lat: number; lon: number; alt: number }) => void
  onPickPlaceResult: (p: { lat: number; lon: number; label: string }) => void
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
      map.fitBounds(positions, { padding: [50, 50], maxZoom: 16 })
    }
  }, [positions, map])
  return null
}

function MapEvents({
  crs,
  onPick,
}: {
  crs: Crs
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

export default function ConsoleMap({
  mode,
  providerId,
  point,
  waypoints,
  plan,
  queue,
  segmentsCount,
  routeDistance,
  routeDuration,
  planning,
  effLoop,
  effDuration,
  liveActive,
  liveTrack,
  liveElapsed,
  liveHold,
  onChangeMode,
  onChangeProvider,
  onSetStaticPoint,
  onAddWaypoint,
  onSetWaypointsAndPlan,
  onClearCurrentRoute,
  onReplan,
  onStartStaticAt,
  onPickPlaceResult,
}: ConsoleMapProps) {
  const mapWrapRef = useRef<HTMLDivElement>(null)
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; lat: number; lon: number } | null>(
    null,
  )
  const [geoOptions, setGeoOptions] = useState<
    Array<{ value: string; label: string; lat: number; lon: number }>
  >([])
  const [geoValue, setGeoValue] = useState('')
  const [geoLoading, setGeoLoading] = useState(false)
  const geoSeq = useRef(0)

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

  const hasRoute = routeDistance > 0 || segmentsCount > 0 || (plan?.geometry.coordinates.length ?? 0) >= 2

  const liveNow = useMemo(() => {
    if (!liveActive || !liveTrack?.length || liveElapsed == null) return null
    const time = Math.max(0, liveElapsed - (liveHold ?? 0))
    const sample = sampleTrack(liveTrack, time)
    if (!sample) return null
    const { from, to, ratio } = sample
    return {
      time,
      lat: from.lat + (to.lat - from.lat) * ratio,
      lon: from.lon + (to.lon - from.lon) * ratio,
      alt: from.alt + (to.alt - from.alt) * ratio,
      speed: from.speed_mps + (to.speed_mps - from.speed_mps) * ratio,
    }
  }, [liveActive, liveTrack, liveElapsed, liveHold])

  const liveDisplay = liveNow ? fromWgs84(liveNow.lat, liveNow.lon, provider.crs) : null

  const liveTrail = useMemo(() => {
    if (!liveNow || !liveTrack?.length) return []
    return liveTrack
      .filter((p) => p.t <= liveNow.time)
      .map((p) => {
        const d = fromWgs84(p.lat, p.lon, provider.crs)
        return [d.lat, d.lon] as [number, number]
      })
  }, [liveNow, liveTrack, provider.crs])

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
    onPickPlaceResult({ lat: item.lat, lon: item.lon, label: item.label })
    setGeoOptions([])
    setGeoValue('')
  }

  const openClampedCtxMenu = (ctx: { x: number; y: number; lat: number; lon: number }) => {
    const rect = mapWrapRef.current?.getBoundingClientRect()
    const x = rect ? Math.max(8, Math.min(ctx.x, rect.width - 230)) : ctx.x
    const y = rect ? Math.max(8, Math.min(ctx.y, rect.height - 230)) : ctx.y
    setCtxMenu({ ...ctx, x, y })
  }

  return (
    <>
      <div className="console-map" ref={mapWrapRef}>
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
                openClampedCtxMenu(ctx)
                return
              }
              if (mode === 'static') {
                onSetStaticPoint({ lat: p.lat, lon: p.lon, alt: point.alt })
                message.success(`静态点 ${p.lat.toFixed(6)}, ${p.lon.toFixed(6)}`)
              } else {
                onAddWaypoint(p)
              }
            }}
          />
          {mode === 'static' && <FlyTo lat={center.lat} lon={center.lon} />}
          {mode === 'route' && <FitRoute positions={fitPositions} />}
          {mode === 'static' ? (
            <CircleMarker
              center={[displayStatic.lat, displayStatic.lon] as [number, number]}
              radius={10}
              pathOptions={{ color: '#2563eb', fillColor: '#2563eb', fillOpacity: 0.9 }}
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
                  pathOptions={{ color: '#2563eb', fillColor: '#fff', fillOpacity: 1, weight: 3 }}
                />
              ))}
              {displayRoute.length > 1 && (
                <Polyline positions={displayRoute} pathOptions={{ color: '#13c2c2', weight: 5 }} />
              )}
              {liveTrail.length > 1 && (
                <Polyline positions={liveTrail} pathOptions={{ color: '#f59e0b', weight: 6, opacity: 0.9 }} />
              )}
              {liveDisplay && (
                <CircleMarker
                  center={[liveDisplay.lat, liveDisplay.lon] as [number, number]}
                  radius={9}
                  pathOptions={{
                    color: '#b45309',
                    fillColor: '#fbbf24',
                    fillOpacity: 1,
                    weight: 3,
                  }}
                />
              )}
            </>
          )}
        </MapContainer>

        <div className="console-overlay console-overlay-tl">
          <Segmented
            value={mode}
            onChange={(v) => {
              onChangeMode(v as SceneMode)
              setCtxMenu(null)
            }}
            options={[
              {
                label: (
                  <Space size={5}>
                    <EnvironmentOutlined />
                    <span>静态点定位</span>
                  </Space>
                ),
                value: 'static',
              },
              {
                label: (
                  <Space size={5}>
                    <NodeIndexOutlined />
                    <span>路径运动</span>
                  </Space>
                ),
                value: 'route',
              },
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
            onSelect={(v) => pickPlace(String(v))}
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
            style={{ width: 232 }}
            onChange={(v) => onChangeProvider(v)}
            options={MAP_PROVIDERS.map((p) => ({
              value: p.id,
              label: (
                <Space size={6} style={{ width: '100%', justifyContent: 'space-between' }}>
                  <span>{p.name}</span>
                  <Tag
                    color={p.crs === 'WGS84' ? 'blue' : 'orange'}
                    style={{ marginInlineEnd: 0, fontSize: 10, lineHeight: '16px', paddingInline: 4 }}
                  >
                    {p.crs}
                  </Tag>
                </Space>
              ),
            }))}
          />
        </div>

        <div className="console-overlay console-overlay-bl">
          <span className="map-hint">
            {mode === 'static'
              ? '点击地图选点 · 右键可一键启动静态模拟'
              : planning
                ? '正在规划路线…'
                : '点击地图添加航点（自动规划路线）· 右键可设起点/终点/静态点'}
          </span>
        </div>

        {liveNow && (
          <div className="console-overlay console-overlay-live">
            <span className="live-dot" />
            <span>
              仿真 <b className="mono-num">{liveNow.time.toFixed(0)} s</b>
            </span>
            <span>
              速度 <b className="mono-num">{liveNow.speed.toFixed(1)} m/s</b>
            </span>
            <span>
              海拔 <b className="mono-num">{liveNow.alt.toFixed(0)} m</b>
            </span>
          </div>
        )}

        {ctxMenu && (
          <div className="ctx-menu" style={{ left: ctxMenu.x, top: ctxMenu.y }}>
            <button
              type="button"
              onClick={() => {
                const p = { lat: ctxMenu.lat, lon: ctxMenu.lon, alt: point.alt }
                onSetStaticPoint(p)
                setCtxMenu(null)
                onStartStaticAt(p)
              }}
            >
              <Space size={8}>
                <PlayCircleFilled style={{ color: '#2563eb' }} />
                <span>
                  在此启动静态{effLoop ? '持续' : ''}模拟（
                  {effLoop ? '直到停止' : `${effDuration}s`}）
                </span>
              </Space>
            </button>
            <button
              type="button"
              onClick={() => {
                onSetStaticPoint({ lat: ctxMenu.lat, lon: ctxMenu.lon, alt: point.alt })
                onChangeMode('static')
                setCtxMenu(null)
                message.success('已设为静态点，点「开始模拟」')
              }}
            >
              <Space size={8}>
                <EnvironmentOutlined style={{ color: '#0284c7' }} />
                <span>仅设为静态点</span>
              </Space>
            </button>
            {mode === 'route' && (
              <>
                <button
                  type="button"
                  onClick={() => {
                    onSetWaypointsAndPlan([{ lat: ctxMenu.lat, lon: ctxMenu.lon }], false)
                    setCtxMenu(null)
                    message.success('已设为路径起点，再点地图添加终点')
                  }}
                >
                  <Space size={8}>
                    <AimOutlined style={{ color: '#16a34a' }} />
                    <span>设为起点</span>
                  </Space>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const p = { lat: ctxMenu.lat, lon: ctxMenu.lon }
                    const start = waypoints[0]
                    if (!start) {
                      onSetWaypointsAndPlan([p], false)
                      setCtxMenu(null)
                      message.success('已设为起点，再点地图添加终点')
                      return
                    }
                    onSetWaypointsAndPlan([start, p], true)
                    setCtxMenu(null)
                  }}
                >
                  <Space size={8}>
                    <FlagOutlined style={{ color: '#dc2626' }} />
                    <span>设为终点</span>
                  </Space>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    onAddWaypoint({ lat: ctxMenu.lat, lon: ctxMenu.lon })
                    setCtxMenu(null)
                  }}
                >
                  <Space size={8}>
                    <PlusOutlined style={{ color: '#2563eb' }} />
                    <span>添加为路径点</span>
                  </Space>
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
              <EnvironmentOutlined /> WGS84{' '}
              <span className="mono-num">
                {point.lat.toFixed(6)}, {point.lon.toFixed(6)}
              </span>
            </Text>
            <Text type="secondary">
              海拔 <span className="mono-num">{point.alt.toFixed(0)} m</span>
            </Text>
            <Text type="secondary">静态定位 · 接收机位置固定</Text>
          </Space>
        ) : (
          <Space size="large" wrap>
            {waypoints.length > 0 && (
              <Text>
                航点 <span className="mono-num">{waypoints.length}</span>
              </Text>
            )}
            {segmentsCount > 0 && (
              <Text>
                队列 <span className="mono-num">{segmentsCount}</span> 段
              </Text>
            )}
            <Text type="secondary">
              {hasRoute ? (
                <>
                  <span className="mono-num">{(routeDistance / 1000).toFixed(2)} km</span>
                  {routeDuration ? (
                    <>
                      {' '}
                      · 预计运动 <span className="mono-num">{Math.round(routeDuration)} s</span>
                    </>
                  ) : null}
                  {segmentsCount > 1 ? ' · 多段已拼接' : ''}
                </>
              ) : (
                '至少添加 2 个点'
              )}
            </Text>
            {(waypoints.length > 0 || plan) && (
              <Button size="small" icon={<DeleteOutlined />} onClick={onClearCurrentRoute}>
                清空当前航点
              </Button>
            )}
            {waypoints.length > 1 && (
              <Button
                size="small"
                icon={<ThunderboltOutlined />}
                loading={planning}
                onClick={onReplan}
              >
                重新规划
              </Button>
            )}
          </Space>
        )}
      </div>
    </>
  )
}
