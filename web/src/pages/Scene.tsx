import { useMemo, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Descriptions,
  Divider,
  List,
  Row,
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
  SaveOutlined,
  ThunderboltOutlined,
} from '@ant-design/icons'
import {
  CircleMarker,
  MapContainer,
  Polyline,
  TileLayer,
  useMapEvents,
} from 'react-leaflet'
import 'leaflet/dist/leaflet.css'
import { DEFAULT_PROVIDER, MAP_PROVIDERS, providerById, type MapProviderId } from '../lib/mapProviders'
import { fromWgs84, toWgs84, type LatLon } from '../lib/coords'

const { Text, Title } = Typography

type Waypoint = LatLon & { alt?: number }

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

const DEFAULT_POINT = { lat: 31.2304, lon: 121.4737 }

function ClickHandler({
  crs,
  onAdd,
}: {
  crs: 'WGS84' | 'GCJ02' | 'BD09'
  onAdd: (p: Waypoint) => void
}) {
  useMapEvents({
    click(e) {
      const wgs = toWgs84(e.latlng.lat, e.latlng.lng, crs)
      onAdd({ lat: wgs.lat, lon: wgs.lon })
    },
  })
  return null
}

export default function Scene() {
  const [providerId, setProviderId] = useState<MapProviderId>(DEFAULT_PROVIDER.id)
  const [mode, setMode] = useState<'driving' | 'walking' | 'cycling'>('driving')
  const [waypoints, setWaypoints] = useState<Waypoint[]>([DEFAULT_POINT])
  const [plan, setPlan] = useState<RoutePlan | null>(null)
  const [loading, setLoading] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)

  const provider = providerById(providerId)
  const centerWgs = waypoints[0] ?? DEFAULT_POINT
  const center = fromWgs84(centerWgs.lat, centerWgs.lon, provider.crs)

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

  const addWaypoint = (p: Waypoint) => {
    setWaypoints((prev) => [...prev, p])
    setPlan(null)
  }

  const removeWaypoint = (idx: number) => {
    setWaypoints((prev) => prev.filter((_, i) => i !== idx))
    setPlan(null)
  }

  const planRoute = async () => {
    if (waypoints.length < 2) {
      message.warning('至少需要两个点')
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
      if (!r.ok) throw new Error(`HTTP ${r.status}`)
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
    if (r.ok) message.success('路线已保存')
    else message.error('保存失败')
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
            <Select
              value={providerId}
              style={{ width: 240 }}
              onChange={(v) => {
                setProviderId(v)
                setPlan(null)
              }}
              options={MAP_PROVIDERS.map((p) => ({ value: p.id, label: p.name }))}
            />
            <Select
              value={mode}
              style={{ width: 110 }}
              onChange={(v) => setMode(v)}
              options={[
                { value: 'driving', label: '驾车' },
                { value: 'walking', label: '步行' },
                { value: 'cycling', label: '骑行' },
              ]}
            />
          </Space>
        }
      >
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 12 }}
          message="免 key 地图：国外 OSM/Esri/Carto；国内高德栅格瓦片（GCJ-02）。Google 官方需要 API key，v1 不启用。"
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
            <ClickHandler crs={provider.crs} onAdd={addWaypoint} />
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
          </MapContainer>
        </div>
        <Text type="secondary" style={{ fontSize: 12 }}>
          点击地图添加航点；切换国内底图时坐标会自动按 GCJ-02 显示/存储转换。
        </Text>
      </Card>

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
              <Text type="secondary">点击“规划路线”后显示距离、时长和转向指令。</Text>
            )}
          </Card>
        </Col>
      </Row>
    </Space>
  )
}
