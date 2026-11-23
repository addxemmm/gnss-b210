import { useEffect, useMemo, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Descriptions,
  Divider,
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
  EnvironmentOutlined,
  ExperimentOutlined,
  SaveOutlined,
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
import { DEFAULT_PROVIDER, MAP_PROVIDERS, providerById, type MapProviderId } from '../lib/mapProviders'
import { fromWgs84, toWgs84, type LatLon } from '../lib/coords'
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

export default function Scene() {
  const [providerId, setProviderId] = useState<MapProviderId>(
    (DEFAULT_POINT.lon < 72.004 || DEFAULT_POINT.lon > 137.8347 || DEFAULT_POINT.lat < 0.8293 || DEFAULT_POINT.lat > 55.8271)
      ? 'esri-imagery'
      : DEFAULT_PROVIDER.id,
  )
  const [sceneMode, setSceneMode] = useState<SceneMode>('static')
  const [mode, setMode] = useState<'driving' | 'walking' | 'cycling'>('driving')
  const [waypoints, setWaypoints] = useState<Waypoint[]>([DEFAULT_POINT])
  const [plan, setPlan] = useState<RoutePlan | null>(null)
  const [loading, setLoading] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)

  const staticPoint = useAppStore((s) => s.staticPoint)
  const setStaticPoint = useAppStore((s) => s.setStaticPoint)
  const setPage = useAppStore((s) => s.setPage)

  const point = staticPoint ?? DEFAULT_POINT
  const provider = providerById(providerId)
  const centerWgs = sceneMode === 'static' ? point : waypoints[0] ?? DEFAULT_POINT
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

  const onMapPick = (p: Waypoint) => {
    if (sceneMode === 'static') {
      setStaticPoint({ lat: p.lat, lon: p.lon, alt: point.alt })
      message.success(`静态点：${p.lat.toFixed(6)}, ${p.lon.toFixed(6)}`)
    } else {
      setWaypoints((prev) => [...prev, p])
      setPlan(null)
    }
  }

  const removeWaypoint = (idx: number) => {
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
    if (r.ok) message.success('路线已保存，可去「运动剖面」配置速度/阶段')
    else message.error('保存失败')
  }

  const useStaticPoint = () => {
    setStaticPoint({ ...point })
    setPage('gnss')
    message.success('已带入 GNSS 配置，下一步选星历并生成任务')
  }

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <Card
        title={
          <Space>
            <EnvironmentOutlined />
            <span>地图选点 / 路径规划</span>
            <Tag color={provider.crs === 'WGS84' ? 'blue' : 'orange'}>{provider.crs}</Tag>
          </Space>
        }
        extra={
          <Space>
            <Segmented
              value={sceneMode}
              onChange={(v) => {
                setSceneMode(v as SceneMode)
                setPlan(null)
              }}
              options={[
                { label: '静态点定位', value: 'static' },
                { label: '路径运动', value: 'route' },
              ]}
            />
            <Select
              value={providerId}
              style={{ width: 220 }}
              onChange={(v) => {
                setProviderId(v)
                setPlan(null)
              }}
              options={MAP_PROVIDERS.map((p) => ({ value: p.id, label: p.name }))}
            />
            {sceneMode === 'route' && (
              <Select
                value={mode}
                style={{ width: 100 }}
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
      >
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 12 }}
          message={
            sceneMode === 'static'
              ? '静态点定位：① 点击地图选接收机位置 → ② 调整海拔 → ③ 点「去 GNSS 配置」生成静态定位信号。'
              : '路径运动：① 点击地图添加至少 2 个航点 → ② 规划路线 → ③ 保存后去「运动剖面」配置速度/阶段/轨迹。'
          }
        />
        <Alert
          type="warning"
          showIcon
          style={{ marginBottom: 12 }}
          message="免 key 底图：默认高德（国内，GCJ-02）；国外可切 OSM / Esri / Carto。Google 官方需要 API key，v1 不启用。"
        />
        {notice && (
          <Alert
            type="warning"
            showIcon
            closable
            onClose={() => setNotice(null)}
            message={notice}
            style={{ marginBottom: 12 }}
          />
        )}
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
                pathOptions={{ color: '#1677ff', fillColor: '#1677ff', fillOpacity: 0.9 }}
              />
            ) : (
              <>
                {displayWaypoints.map((p, i) => (
                  <CircleMarker
                    key={`${p.lat}-${p.lon}-${i}`}
                    center={[p.lat, p.lon] as [number, number]}
                    radius={7}
                    pathOptions={{ color: '#1677ff', fillColor: '#1677ff', fillOpacity: 0.85 }}
                  />
                ))}
                {displayRoute.length > 1 && (
                  <Polyline positions={displayRoute} pathOptions={{ color: '#13c2c2', weight: 4 }} />
                )}
              </>
            )}
          </MapContainer>
        </div>
        <Text type="secondary" style={{ fontSize: 12 }}>
          {sceneMode === 'static'
            ? '点击地图设置接收机位置；内部始终保存 WGS84，高德底图显示时自动转 GCJ-02。'
            : '点击地图添加航点；切换国内底图时坐标会自动按 GCJ-02 显示/存储转换。'}
        </Text>
      </Card>

      {sceneMode === 'static' ? (
        <Card
          title="静态定位点"
          extra={
            <Button type="primary" icon={<ExperimentOutlined />} onClick={useStaticPoint}>
              去 GNSS 配置
            </Button>
          }
        >
          <Row gutter={16} align="bottom">
            <Col xs={24} md={6}>
              <Text type="secondary">纬度</Text>
              <InputNumber
                min={-90}
                max={90}
                step={0.000001}
                value={point.lat}
                style={{ width: '100%' }}
                onChange={(v) => setStaticPoint({ ...point, lat: v ?? point.lat })}
              />
            </Col>
            <Col xs={24} md={6}>
              <Text type="secondary">经度</Text>
              <InputNumber
                min={-180}
                max={180}
                step={0.000001}
                value={point.lon}
                style={{ width: '100%' }}
                onChange={(v) => setStaticPoint({ ...point, lon: v ?? point.lon })}
              />
            </Col>
            <Col xs={24} md={6}>
              <Text type="secondary">海拔 m</Text>
              <InputNumber
                min={-500}
                max={20000}
                step={1}
                value={point.alt}
                style={{ width: '100%' }}
                onChange={(v) => setStaticPoint({ ...point, alt: v ?? point.alt })}
              />
            </Col>
            <Col xs={24} md={6}>
              <Button
                icon={<AimOutlined />}
                onClick={() => setStaticPoint({ ...DEFAULT_POINT })}
                style={{ width: '100%' }}
              >
                恢复默认点
              </Button>
            </Col>
          </Row>
          <Divider />
          <Descriptions size="small" column={2}>
            <Descriptions.Item label="WGS84">
              {point.lat.toFixed(6)}, {point.lon.toFixed(6)}, {point.alt.toFixed(1)} m
            </Descriptions.Item>
            <Descriptions.Item label="显示坐标系">
              {provider.crs} · {displayStatic.lat.toFixed(6)}, {displayStatic.lon.toFixed(6)}
            </Descriptions.Item>
          </Descriptions>
          <Alert
            type="info"
            showIcon
            style={{ marginTop: 12 }}
            message="下一步：点「去 GNSS 配置」后选星历、时长、CN0，生成静态定位 IQ；再到「任务 / 发射」看产物/dry-run。"
          />
        </Card>
      ) : (
        <Row gutter={[16, 16]}>
          <Col xs={24} lg={12}>
            <Card
              title={`航点（${waypoints.length}）`}
              extra={
                <Space>
                  <Button icon={<AimOutlined />} onClick={() => setWaypoints([DEFAULT_POINT])}>
                    重置
                  </Button>
                  <Button type="primary" icon={<ThunderboltOutlined />} loading={loading} onClick={planRoute}>
                    规划路线
                  </Button>
                </Space>
              }
            >
              <List
                size="small"
                dataSource={waypoints}
                renderItem={(w, i) => (
                  <List.Item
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
                    <Space>
                      <Tag>{i + 1}</Tag>
                      <Text>
                        {w.lat.toFixed(6)}, {w.lon.toFixed(6)}
                      </Text>
                      <Text type="secondary" style={{ fontSize: 12 }}>
                        WGS84
                      </Text>
                    </Space>
                  </List.Item>
                )}
              />
              <Divider />
              <Text type="secondary" style={{ fontSize: 12 }}>
                路线 provider：OSRM 公共实例（免 key）；失败时后端回退为直线。
              </Text>
            </Card>
          </Col>
          <Col xs={24} lg={12}>
            <Card
              title="路线结果"
              extra={
                <Button icon={<SaveOutlined />} disabled={!plan} onClick={saveRoute}>
                  保存
                </Button>
              }
            >
              {plan ? (
                <>
                  <Descriptions column={2} size="small">
                    <Descriptions.Item label="距离">
                      {(plan.distance_m / 1000).toFixed(2)} km
                    </Descriptions.Item>
                    <Descriptions.Item label="时长">
                      {Math.round(plan.duration_s / 60)} min
                    </Descriptions.Item>
                    <Descriptions.Item label="provider">{plan.provider}</Descriptions.Item>
                    <Descriptions.Item label="模式">{plan.mode}</Descriptions.Item>
                  </Descriptions>
                  <Divider />
                  <div style={{ maxHeight: 240, overflow: 'auto' }}>
                    <List
                      size="small"
                      dataSource={plan.steps}
                      locale={{ emptyText: '无转向指令（手动/直线）' }}
                      renderItem={(s) => (
                        <List.Item>
                          <Space direction="vertical" size={0}>
                            <Text>{s.instruction || s.maneuver || '继续'}</Text>
                            <Text type="secondary" style={{ fontSize: 12 }}>
                              {Math.round(s.distance_m)} m
                            </Text>
                          </Space>
                        </List.Item>
                      )}
                    />
                  </div>
                </>
              ) : (
                <Text type="secondary">点击「规划路线」后显示距离、时长和转向指令。</Text>
              )}
            </Card>
          </Col>
        </Row>
      )}
    </Space>
  )
}
