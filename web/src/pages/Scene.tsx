import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Descriptions,
  Divider,
  Empty,
  InputNumber,
  List,
  Row,
  Segmented,
  Select,
  Space,
  Tag,
  Typography,
  message,
} from 'antd'
import {
  AimOutlined,
  DeleteOutlined,
  ExperimentOutlined,
  EyeOutlined,
  GlobalOutlined,
  LineChartOutlined,
  ReloadOutlined,
  SaveOutlined,
  SendOutlined,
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
import PageHeader from '../components/common/PageHeader'
import { getRoutes, type RouteItem } from '../lib/api'
import { fromWgs84, toWgs84, type LatLon } from '../lib/coords'
import { DEFAULT_PROVIDER, MAP_PROVIDERS, providerById, type MapProviderId } from '../lib/mapProviders'
import { useAppStore } from '../store/appStore'

const { Text } = Typography

type Waypoint = LatLon & { alt?: number }
type SceneMode = 'static' | 'route'

type RouteStep = {
  instruction: string
  distance_m: number
  duration_s: number
  maneuver: string
  name: string
}

type RoutePlan = {
  geometry: { type: 'LineString'; coordinates: [number, number][] }
  distance_m: number
  duration_s: number
  steps: RouteStep[]
  provider: string
  mode: string
  crs: string
  warning?: string
}

const DEFAULT_POINT = { lat: -1.2864, lon: 36.8172, alt: 1795 } // Nairobi

function ClickHandler({
  crs,
  onPick,
}: {
  crs: 'WGS84' | 'GCJ02' | 'BD09'
  onPick: (p: Waypoint) => void
}) {
  useMapEvents({
    click(e) {
      const wgs = toWgs84(e.latlng.lat, e.latlng.lng, crs)
      onPick({ lat: wgs.lat, lon: wgs.lon })
    },
  })
  return null
}

function FlyTo({ lat, lon }: { lat: number; lon: number }) {
  const map = useMap()
  useEffect(() => {
    map.setView([lat, lon], map.getZoom(), { animate: true })
  }, [lat, lon, map])
  return null
}

function fmtDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return '0 s'
  if (seconds < 90) return `${Math.round(seconds)} s`
  return `${Math.round(seconds / 60)} min`
}

export default function Scene() {
  const [providerId, setProviderId] = useState<MapProviderId>(
    DEFAULT_POINT.lon < 72.004 ||
      DEFAULT_POINT.lon > 137.8347 ||
      DEFAULT_POINT.lat < 0.8293 ||
      DEFAULT_POINT.lat > 55.8271
      ? 'osm'
      : DEFAULT_PROVIDER.id,
  )
  const [sceneMode, setSceneMode] = useState<SceneMode>('static')
  const [mode, setMode] = useState<'driving' | 'walking' | 'cycling'>('driving')
  const [waypoints, setWaypoints] = useState<Waypoint[]>([DEFAULT_POINT])
  const [plan, setPlan] = useState<RoutePlan | null>(null)
  const [savedRoutes, setSavedRoutes] = useState<RouteItem[]>([])
  const [routesLoading, setRoutesLoading] = useState(false)
  const [previewRoute, setPreviewRoute] = useState<RouteItem | null>(null)
  const [loading, setLoading] = useState(false)
  const [savingRoute, setSavingRoute] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)

  const staticPoint = useAppStore((s) => s.staticPoint)
  const setStaticPoint = useAppStore((s) => s.setStaticPoint)
  const setPendingRoute = useAppStore((s) => s.setPendingRoute)
  const setPage = useAppStore((s) => s.setPage)

  const loadRoutes = useCallback(async () => {
    setRoutesLoading(true)
    try {
      setSavedRoutes(await getRoutes())
    } catch {
      setSavedRoutes([])
    } finally {
      setRoutesLoading(false)
    }
  }, [])

  useEffect(() => {
    void loadRoutes()
  }, [loadRoutes])

  const point = staticPoint ?? DEFAULT_POINT
  const provider = providerById(providerId)

  const centerWgs = useMemo(() => {
    if (sceneMode === 'static') return point
    if (previewRoute?.geometry.coordinates.length) {
      const [lon, lat] = previewRoute.geometry.coordinates[0]
      return { lat, lon }
    }
    return waypoints[0] ?? DEFAULT_POINT
  }, [sceneMode, point, previewRoute, waypoints])

  const center = fromWgs84(centerWgs.lat, centerWgs.lon, provider.crs)
  const displayStatic = fromWgs84(point.lat, point.lon, provider.crs)

  const displayWaypoints = useMemo(
    () => waypoints.map((w) => fromWgs84(w.lat, w.lon, provider.crs)),
    [waypoints, provider.crs],
  )

  const activeRouteCoords = useMemo(() => {
    const raw = plan?.geometry.coordinates ?? previewRoute?.geometry.coordinates
    if (!raw?.length) return []
    return raw.map(([lon, lat]) => {
      const p = fromWgs84(lat, lon, provider.crs)
      return [p.lat, p.lon] as [number, number]
    })
  }, [plan, previewRoute, provider.crs])

  const onMapPick = (p: Waypoint) => {
    if (sceneMode === 'static') {
      setStaticPoint({ lat: p.lat, lon: p.lon, alt: point.alt })
      message.success(`静态点：${p.lat.toFixed(6)}, ${p.lon.toFixed(6)}`)
    } else {
      setPreviewRoute(null)
      setWaypoints((prev) => [...prev, p])
      setPlan(null)
    }
  }

  const removeWaypoint = (idx: number) => {
    setPreviewRoute(null)
    setWaypoints((prev) => prev.filter((_, i) => i !== idx))
    setPlan(null)
  }

  const planRoute = async () => {
    if (waypoints.length < 2) {
      message.warning('路径模式至少需要两个航点')
      return
    }
    setLoading(true)
    setNotice(null)
    setPreviewRoute(null)
    try {
      const r = await fetch('/api/v1/routes/plan', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ mode, provider: 'osrm', waypoints }),
      })
      if (!r.ok) throw new Error(await r.text())
      const data = (await r.json()) as RoutePlan
      setPlan(data)
      if (data.warning) setNotice(data.warning)
    } catch (e) {
      setNotice(String(e))
    } finally {
      setLoading(false)
    }
  }

  const saveRoute = async () => {
    if (!plan) return
    setSavingRoute(true)
    try {
      const r = await fetch('/api/v1/routes', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: `route-${new Date().toISOString().slice(0, 19)}`,
          mode,
          provider: plan.provider,
          geometry: plan.geometry,
          distance_m: plan.distance_m,
          duration_s: plan.duration_s,
          steps: plan.steps,
          waypoints,
        }),
      })
      if (!r.ok) throw new Error(await r.text())
      message.success('路线已保存至路线库')
      await loadRoutes()
    } catch (e) {
      message.error(e instanceof Error ? e.message : '保存失败')
    } finally {
      setSavingRoute(false)
    }
  }

  const sendStaticToConsole = () => {
    setStaticPoint({ ...point })
    setPage('console')
    message.success('静态点已发送到任务台')
  }

  const sendStaticToGnss = () => {
    setStaticPoint({ ...point })
    setPage('gnss')
    message.success('已带入离线生成配置')
  }

  const handlePreviewSavedRoute = (route: RouteItem) => {
    setSceneMode('route')
    setPlan(null)
    setPreviewRoute(route)
    if (route.waypoints?.length) {
      setWaypoints(route.waypoints)
    }
  }

  const sendRouteToConsole = (route: RouteItem) => {
    setPendingRoute(route)
    setPage('console')
    message.success(`路线「${route.name ?? route.id}」已发送到任务台`)
  }

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <PageHeader
        icon={<GlobalOutlined />}
        title="场景与路线"
        subtitle="高精度静态坐标点标定、多航点路径规划与已保存路线库管理，一键推送至任务台或离线生成。"
        badge={<Tag color={provider.crs === 'WGS84' ? 'blue' : 'orange'}>{provider.crs}</Tag>}
        extra={
          <Space wrap>
            <Segmented
              value={sceneMode}
              onChange={(v) => {
                setSceneMode(v as SceneMode)
                setPlan(null)
              }}
              options={[
                { label: '静态点定位', value: 'static' },
                { label: '路径规划', value: 'route' },
              ]}
            />
            <Select
              value={providerId}
              style={{ width: 210 }}
              onChange={(v) => {
                setProviderId(v)
                setPlan(null)
              }}
              options={MAP_PROVIDERS.map((p) => ({ value: p.id, label: p.name }))}
            />
            {sceneMode === 'route' && (
              <Select
                value={mode}
                style={{ width: 96 }}
                onChange={(v) => setMode(v)}
                options={[
                  { value: 'driving', label: '驾车' },
                  { value: 'walking', label: '步行' },
                  { value: 'cycling', label: '骑行' },
                ]}
              />
            )}
          </Space>
        }
      />

      {notice && (
        <Alert
          type="warning"
          showIcon
          closable
          onClose={() => setNotice(null)}
          message={notice}
        />
      )}

      <Row gutter={[16, 16]} align="top">
        <Col xs={24} xl={14}>
          <Card
            size="small"
            bodyStyle={{ padding: 12 }}
            title={
              <Space size={8}>
                <Text strong>交互式地图</Text>
                <Tag color={provider.crs === 'WGS84' ? 'blue' : 'orange'} style={{ marginInlineEnd: 0 }}>
                  显示 {provider.crs}
                </Tag>
                <Tag color="default" style={{ marginInlineEnd: 0 }}>
                  存储 WGS84
                </Tag>
              </Space>
            }
          >
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                padding: '6px 10px',
                marginBottom: 10,
                borderRadius: 8,
                background: '#f8fafc',
                border: '1px solid var(--border-subtle)',
                fontSize: 12,
                color: 'var(--text-secondary)',
                flexWrap: 'wrap',
              }}
            >
              <span>
                {sceneMode === 'static'
                  ? '点击地图设置静态接收机位置；国内底图自动进行 GCJ-02 显示偏移校正。'
                  : previewRoute
                    ? `正在预览路线：${previewRoute.name ?? previewRoute.id}`
                    : '点击地图依次添加航点（至少 2 点），规划后可保存至路线库。'}
              </span>
              <span className="mono-num" style={{ color: 'var(--text-muted)' }}>
                {provider.name}
              </span>
            </div>

            <div className="map-wrap">
              <MapContainer
                key={provider.id}
                center={[center.lat, center.lon] as [number, number]}
                zoom={13}
                className="map-canvas"
                scrollWheelZoom
              >
                <TileLayer
                  key={provider.id}
                  url={provider.url}
                  subdomains={provider.subdomains ?? ['a', 'b', 'c']}
                  attribution={provider.attribution}
                  maxZoom={provider.maxZoom}
                />
                <ClickHandler crs={provider.crs} onPick={onMapPick} />
                <FlyTo lat={center.lat} lon={center.lon} />
                {sceneMode === 'static' ? (
                  <CircleMarker
                    center={[displayStatic.lat, displayStatic.lon] as [number, number]}
                    radius={9}
                    pathOptions={{ color: '#2563eb', fillColor: '#2563eb', fillOpacity: 0.9 }}
                  />
                ) : (
                  <>
                    {displayWaypoints.map((p, i) => (
                      <CircleMarker
                        key={`${p.lat}-${p.lon}-${i}`}
                        center={[p.lat, p.lon] as [number, number]}
                        radius={7}
                        pathOptions={{ color: '#2563eb', fillColor: '#2563eb', fillOpacity: 0.85 }}
                      />
                    ))}
                    {activeRouteCoords.length > 1 && (
                      <Polyline
                        positions={activeRouteCoords}
                        pathOptions={{
                          color: previewRoute ? '#0284c7' : '#2563eb',
                          weight: 4,
                        }}
                      />
                    )}
                  </>
                )}
              </MapContainer>
            </div>
          </Card>
        </Col>

        <Col xs={24} xl={10}>
          <Space direction="vertical" size="middle" style={{ width: '100%' }}>
            {sceneMode === 'static' ? (
              <Card
                title="静态定位点 (WGS84)"
                size="small"
                extra={
                  <Button
                    size="small"
                    icon={<AimOutlined />}
                    onClick={() => setStaticPoint({ ...DEFAULT_POINT })}
                  >
                    恢复默认点
                  </Button>
                }
              >
                <Row gutter={[12, 12]}>
                  <Col xs={24} sm={8}>
                    <div className="section-label">纬度 Lat (°)</div>
                    <InputNumber
                      className="mono-num"
                      min={-90}
                      max={90}
                      step={0.000001}
                      value={point.lat}
                      style={{ width: '100%' }}
                      onChange={(v) => setStaticPoint({ ...point, lat: v ?? point.lat })}
                    />
                  </Col>
                  <Col xs={24} sm={8}>
                    <div className="section-label">经度 Lon (°)</div>
                    <InputNumber
                      className="mono-num"
                      min={-180}
                      max={180}
                      step={0.000001}
                      value={point.lon}
                      style={{ width: '100%' }}
                      onChange={(v) => setStaticPoint({ ...point, lon: v ?? point.lon })}
                    />
                  </Col>
                  <Col xs={24} sm={8}>
                    <div className="section-label">海拔 Alt (m)</div>
                    <InputNumber
                      className="mono-num"
                      min={-500}
                      max={20000}
                      step={1}
                      value={point.alt}
                      style={{ width: '100%' }}
                      onChange={(v) => setStaticPoint({ ...point, alt: v ?? point.alt })}
                    />
                  </Col>
                </Row>

                <Divider style={{ margin: '12px 0' }} />

                <Descriptions size="small" column={1} bordered>
                  <Descriptions.Item label="WGS84 基准">
                    <span className="mono-num">
                      {point.lat.toFixed(6)}, {point.lon.toFixed(6)}, {point.alt.toFixed(1)} m
                    </span>
                  </Descriptions.Item>
                  <Descriptions.Item label={`显示 (${provider.crs})`}>
                    <span className="mono-num">
                      {displayStatic.lat.toFixed(6)}, {displayStatic.lon.toFixed(6)}
                    </span>
                  </Descriptions.Item>
                </Descriptions>

                <Space wrap style={{ marginTop: 14, width: '100%' }}>
                  <Button type="primary" icon={<SendOutlined />} onClick={sendStaticToConsole}>
                    发送到任务台
                  </Button>
                  <Button icon={<ExperimentOutlined />} onClick={sendStaticToGnss}>
                    去离线生成
                  </Button>
                </Space>
              </Card>
            ) : (
              <Card
                title={`航点与路径规划（${waypoints.length} 点）`}
                size="small"
                extra={
                  <Space size={6}>
                    <Button
                      size="small"
                      icon={<AimOutlined />}
                      onClick={() => {
                        setWaypoints([DEFAULT_POINT])
                        setPlan(null)
                        setPreviewRoute(null)
                      }}
                    >
                      重置
                    </Button>
                    <Button
                      size="small"
                      type="primary"
                      icon={<ThunderboltOutlined />}
                      loading={loading}
                      onClick={planRoute}
                    >
                      规划路线
                    </Button>
                  </Space>
                }
              >
                <div style={{ maxHeight: 168, overflowY: 'auto' }}>
                  <List
                    size="small"
                    dataSource={waypoints}
                    renderItem={(w, i) => (
                      <List.Item
                        style={{ padding: '6px 0' }}
                        actions={[
                          <Button
                            key="del"
                            type="text"
                            danger
                            size="small"
                            icon={<DeleteOutlined />}
                            onClick={() => removeWaypoint(i)}
                          />,
                        ]}
                      >
                        <Space size={6}>
                          <Tag className="mono-num" style={{ marginInlineEnd: 0 }}>
                            {i + 1}
                          </Tag>
                          <Text className="mono-num">
                            {w.lat.toFixed(6)}, {w.lon.toFixed(6)}
                          </Text>
                        </Space>
                      </List.Item>
                    )}
                  />
                </div>

                {plan && (
                  <>
                    <Divider style={{ margin: '10px 0' }} />
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        marginBottom: 8,
                      }}
                    >
                      <Space size={12}>
                        <Text strong className="mono-num">
                          {(plan.distance_m / 1000).toFixed(2)} km
                        </Text>
                        <Text type="secondary" className="mono-num">
                          {fmtDuration(plan.duration_s)}
                        </Text>
                        <Tag>{plan.provider}</Tag>
                      </Space>
                      <Button
                        size="small"
                        type="primary"
                        icon={<SaveOutlined />}
                        loading={savingRoute}
                        onClick={saveRoute}
                      >
                        保存到路线库
                      </Button>
                    </div>
                    <div style={{ maxHeight: 140, overflowY: 'auto' }}>
                      <List
                        size="small"
                        dataSource={plan.steps}
                        locale={{ emptyText: '无转向指令（手动/直线）' }}
                        renderItem={(s) => (
                          <List.Item style={{ padding: '4px 0' }}>
                            <Space style={{ width: '100%', justifyContent: 'space-between' }}>
                              <Text style={{ fontSize: 12 }}>
                                {s.instruction || s.maneuver || '继续'}
                              </Text>
                              <Text type="secondary" className="mono-num" style={{ fontSize: 12 }}>
                                {Math.round(s.distance_m)} m
                              </Text>
                            </Space>
                          </List.Item>
                        )}
                      />
                    </div>
                  </>
                )}
              </Card>
            )}

            <Card
              title={`已保存路线库（${savedRoutes.length}）`}
              size="small"
              extra={
                <Space size={6}>
                  <Button
                    size="small"
                    icon={<LineChartOutlined />}
                    onClick={() => setPage('motion')}
                  >
                    去运动剖面
                  </Button>
                  <Button
                    size="small"
                    icon={<ReloadOutlined />}
                    loading={routesLoading}
                    onClick={() => void loadRoutes()}
                  />
                </Space>
              }
            >
              {savedRoutes.length ? (
                <div style={{ maxHeight: 310, overflowY: 'auto' }}>
                  <List
                    size="small"
                    loading={routesLoading}
                    dataSource={savedRoutes}
                    renderItem={(route) => {
                      const isActive = previewRoute?.id === route.id
                      return (
                        <List.Item
                          style={{
                            padding: '8px 10px',
                            marginBottom: 6,
                            borderRadius: 8,
                            border: isActive
                              ? '1px solid var(--accent-primary)'
                              : '1px solid var(--border-subtle)',
                            background: isActive ? '#eff6ff' : '#ffffff',
                          }}
                        >
                          <div style={{ width: '100%' }}>
                            <div
                              style={{
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                gap: 8,
                              }}
                            >
                              <Text strong ellipsis style={{ maxWidth: 210 }}>
                                {route.name ?? route.id}
                              </Text>
                              <Space size={6} className="mono-num" style={{ fontSize: 12 }}>
                                <Tag color="blue" style={{ marginInlineEnd: 0 }}>
                                  {(route.distance_m / 1000).toFixed(2)} km
                                </Tag>
                                <Text type="secondary">{fmtDuration(route.duration_s)}</Text>
                              </Space>
                            </div>
                            <div
                              style={{
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                gap: 8,
                                marginTop: 6,
                              }}
                            >
                              <Text type="secondary" className="mono-num" style={{ fontSize: 11.5 }}>
                                轨迹点 {route.geometry.coordinates.length}
                              </Text>
                              <Space size={6}>
                                <Button
                                  size="small"
                                  icon={<EyeOutlined />}
                                  type={isActive ? 'primary' : 'default'}
                                  ghost={isActive}
                                  onClick={() => handlePreviewSavedRoute(route)}
                                >
                                  预览
                                </Button>
                                <Button
                                  size="small"
                                  type="primary"
                                  icon={<SendOutlined />}
                                  onClick={() => sendRouteToConsole(route)}
                                >
                                  发送到任务台
                                </Button>
                              </Space>
                            </div>
                          </div>
                        </List.Item>
                      )
                    }}
                  />
                </div>
              ) : (
                <Empty
                  image={Empty.PRESENTED_IMAGE_SIMPLE}
                  description="暂无已保存路线，可在「路径规划」中规划并保存"
                />
              )}
            </Card>
          </Space>
        </Col>
      </Row>
    </Space>
  )
}
