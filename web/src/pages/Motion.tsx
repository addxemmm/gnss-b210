import { useEffect, useMemo, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Collapse,
  Form,
  InputNumber,
  Row,
  Select,
  Space,
  Table,
  Tag,
  Typography,
  message,
} from 'antd'
import {
  ClockCircleOutlined,
  DashboardOutlined,
  DeleteOutlined,
  DotChartOutlined,
  EnvironmentOutlined,
  ExperimentOutlined,
  LineChartOutlined,
  PlayCircleOutlined,
  PlusOutlined,
  SaveOutlined,
} from '@ant-design/icons'
import SpeedChart from '../components/SpeedChart'
import PageHeader from '../components/common/PageHeader'
import StatCard from '../components/common/StatCard'
import {
  getMotionPresets,
  getRoutes,
  previewMotion,
  saveTrajectory,
  type MotionPreset,
  type RouteItem,
  type TrajectoryRequest,
  type TrajectoryResponse,
} from '../lib/api'
import { useAppStore } from '../store/appStore'

const { Text } = Typography

type PhaseType = 'idle' | 'launch' | 'accel' | 'cruise' | 'decel' | 'brake' | 'stop' | 'turn'

type PhaseDraft = {
  type: PhaseType
  duration_s?: number
  target_speed_mps?: number
  accel_mps2?: number
  decel_mps2?: number
  stop_s?: number
}

const PHASE_OPTIONS: { value: PhaseType; label: string }[] = [
  { value: 'idle', label: '怠速/等待' },
  { value: 'launch', label: '起步反应' },
  { value: 'accel', label: '加速' },
  { value: 'cruise', label: '巡航' },
  { value: 'decel', label: '减速' },
  { value: 'brake', label: '刹车' },
  { value: 'stop', label: '停止' },
  { value: 'turn', label: '转弯' },
]

const PHASE_TEMPLATES: Record<string, { label: string; phases: PhaseDraft[] }> = {
  auto: { label: '自动（梯形曲线）', phases: [] },
  city_stop_go: {
    label: '城市走走停停',
    phases: [
      { type: 'accel', target_speed_mps: 12, accel_mps2: 1.2 },
      { type: 'cruise', target_speed_mps: 12, duration_s: 12 },
      { type: 'decel', target_speed_mps: 0, decel_mps2: 2.0 },
      { type: 'stop', stop_s: 3 },
      { type: 'accel', target_speed_mps: 12, accel_mps2: 1.2 },
      { type: 'cruise', target_speed_mps: 12, duration_s: 12 },
      { type: 'decel', target_speed_mps: 0, decel_mps2: 2.0 },
      { type: 'stop', stop_s: 2 },
      { type: 'cruise', target_speed_mps: 12 },
    ],
  },
  highway: {
    label: '高速巡航',
    phases: [
      { type: 'accel', target_speed_mps: 28, accel_mps2: 1.0 },
      { type: 'cruise', target_speed_mps: 28 },
      { type: 'decel', target_speed_mps: 0, decel_mps2: 1.8 },
    ],
  },
  walk: {
    label: '步行（起步/停）',
    phases: [
      { type: 'idle', duration_s: 0.8 },
      { type: 'accel', target_speed_mps: 1.4, accel_mps2: 0.8 },
      { type: 'cruise', target_speed_mps: 1.4 },
      { type: 'decel', target_speed_mps: 0, decel_mps2: 1.0 },
      { type: 'stop', stop_s: 2 },
    ],
  },
  bike: {
    label: '骑行',
    phases: [
      { type: 'accel', target_speed_mps: 5, accel_mps2: 1.0 },
      { type: 'cruise', target_speed_mps: 5 },
      { type: 'decel', target_speed_mps: 0, decel_mps2: 1.2 },
    ],
  },
  motorcycle: {
    label: '摩托车',
    phases: [
      { type: 'idle', duration_s: 1.0 },
      { type: 'accel', target_speed_mps: 20, accel_mps2: 2.5 },
      { type: 'cruise', target_speed_mps: 20 },
      { type: 'decel', target_speed_mps: 0, decel_mps2: 4.0 },
    ],
  },
  stop_turn: {
    label: '停车 + 转弯',
    phases: [
      { type: 'accel', target_speed_mps: 8, accel_mps2: 1.2 },
      { type: 'cruise', target_speed_mps: 8 },
      { type: 'decel', target_speed_mps: 0, decel_mps2: 2.0 },
      { type: 'stop', stop_s: 2 },
      { type: 'turn', target_speed_mps: 6 },
      { type: 'decel', target_speed_mps: 0, decel_mps2: 1.5 },
    ],
  },
}

export default function Motion() {
  const [routes, setRoutes] = useState<RouteItem[]>([])
  const [presets, setPresets] = useState<MotionPreset[]>([])
  const [routeId, setRouteId] = useState<string>()
  const [presetId, setPresetId] = useState<string>('car_city')
  const [templateId, setTemplateId] = useState<string>('auto')
  const [phases, setPhases] = useState<PhaseDraft[]>([])
  const [targetSpeed, setTargetSpeed] = useState(12)
  const [accel, setAccel] = useState(1.2)
  const [decel, setDecel] = useState(2.0)
  const [stopAtEnd, setStopAtEnd] = useState(0)
  const [preview, setPreview] = useState<TrajectoryResponse | null>(null)
  const [lastRequest, setLastRequest] = useState<TrajectoryRequest | null>(null)
  const [savedPath, setSavedPath] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const setPage = useAppStore((s) => s.setPage)

  const loadRoutes = () =>
    getRoutes()
      .then((rs) => {
        setRoutes(rs)
        setRouteId((cur) => cur ?? rs[0]?.id)
      })
      .catch(() => setRoutes([]))

  useEffect(() => {
    void loadRoutes()
    getMotionPresets()
      .then((p) => {
        setPresets(p)
        if (p[0]) setPresetId(p[0].id)
      })
      .catch(() => setPresets([]))
  }, [])

  useEffect(() => {
    const p = presets.find((x) => x.id === presetId)
    if (p) {
      setTargetSpeed(p.target_speed_mps)
      setAccel(p.accel_mps2)
      setDecel(p.decel_mps2)
    }
  }, [presetId, presets])

  const route = useMemo(() => routes.find((r) => r.id === routeId), [routes, routeId])

  const maxSpeedMps = useMemo(() => {
    if (!preview?.points.length) return 0
    let max = 0
    for (const pt of preview.points) {
      if (pt.speed_mps > max) max = pt.speed_mps
    }
    return max
  }, [preview])

  const uniquePhases = useMemo(() => {
    if (!preview?.points.length) return []
    return Array.from(new Set(preview.points.map((p) => p.phase).filter(Boolean)))
  }, [preview])

  const applyTemplate = (id: string) => {
    setTemplateId(id)
    setPhases((PHASE_TEMPLATES[id]?.phases ?? []).map((p) => ({ ...p })))
    setPreview(null)
  }

  const updatePhase = (idx: number, patch: Partial<PhaseDraft>) => {
    setPhases((prev) => prev.map((p, i) => (i === idx ? { ...p, ...patch } : p)))
  }

  const addPhase = () => {
    setPhases((prev) => [...prev, { type: 'accel', target_speed_mps: targetSpeed, accel_mps2: accel }])
  }

  const createSampleRoute = async () => {
    try {
      const r = await fetch('/api/v1/routes', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: '示例路线 1km',
          mode: 'driving',
          provider: 'manual',
          geometry: {
            type: 'LineString',
            coordinates: [
              [121.4737, 31.2304],
              [121.4842055, 31.2304],
            ],
          },
          distance_m: 1000.9,
          duration_s: 91.4,
          steps: [],
          waypoints: [
            { lat: 31.2304, lon: 121.4737 },
            { lat: 31.2304, lon: 121.4842055 },
          ],
        }),
      })
      if (!r.ok) throw new Error(await r.text())
      const doc = await r.json()
      await loadRoutes()
      setRouteId(doc.id)
      message.success('已创建示例路线')
    } catch (e) {
      message.error(String(e))
    }
  }

  const runPreview = async () => {
    if (!route) {
      message.warning('先选择一条已保存路线（或点“示例”）')
      return
    }
    setLoading(true)
    setError(null)
    setSavedPath(null)
    try {
      const req: TrajectoryRequest = {
        geometry: route.geometry,
        altitude_m: 10,
        rate_hz: 10,
        profile: {
          name: `preview-${presetId}`,
          preset: presetId,
          target_speed_mps: targetSpeed,
          accel_mps2: accel,
          decel_mps2: decel,
          stop_at_end_s: stopAtEnd,
          phases,
        },
      }
      setLastRequest(req)
      setPreview(await previewMotion(req))
    } catch (e) {
      setError(String(e))
    } finally {
      setLoading(false)
    }
  }

  const saveTrajectoryCsv = async () => {
    if (!lastRequest) return
    try {
      const meta = await saveTrajectory(lastRequest)
      setSavedPath(meta.path)
      message.success(`轨迹已保存：${meta.path}`)
    } catch (e) {
      message.error(String(e))
    }
  }

  const saveProfile = async () => {
    try {
      const r = await fetch('/api/v1/motion/profiles', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: `profile-${presetId}-${templateId}`,
          preset: presetId,
          target_speed_mps: targetSpeed,
          accel_mps2: accel,
          decel_mps2: decel,
          stop_at_end_s: stopAtEnd,
          phases,
        }),
      })
      if (!r.ok) throw new Error(await r.text())
      message.success('运动剖面已保存')
    } catch (e) {
      message.error(String(e))
    }
  }

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <PageHeader
        icon={<LineChartOutlined />}
        title="运动剖面"
        subtitle="基于路线几何配置动力学预设与加减速阶段，预览速度曲线并导出 10 Hz 轨迹 CSV 供离线 IQ 生成。"
      />

      {error && <Alert type="error" showIcon message="预览失败" description={error} />}

      <Card title="运动配置" size="small">
        <Form layout="vertical">
          <Row gutter={16}>
            <Col xs={24} md={12} xl={5}>
              <Form.Item label="路线">
                <Space.Compact style={{ width: '100%' }}>
                  <Select
                    style={{ width: '100%' }}
                    placeholder="选择已保存路线"
                    value={routeId}
                    onChange={setRouteId}
                    options={routes.map((r) => ({
                      value: r.id,
                      label: `${r.name ?? r.id} (${(r.distance_m / 1000).toFixed(2)} km)`,
                    }))}
                  />
                  <Button onClick={createSampleRoute}>示例</Button>
                </Space.Compact>
              </Form.Item>
            </Col>
            <Col xs={24} md={12} xl={4}>
              <Form.Item label="预设">
                <Select
                  value={presetId}
                  onChange={setPresetId}
                  options={presets.map((p) => ({ value: p.id, label: p.name }))}
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={12} xl={4}>
              <Form.Item label="阶段模板">
                <Select
                  value={templateId}
                  onChange={applyTemplate}
                  options={Object.entries(PHASE_TEMPLATES).map(([id, v]) => ({
                    value: id,
                    label: v.label,
                  }))}
                />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={3}>
              <Form.Item label="目标速度 m/s">
                <InputNumber
                  className="mono-num"
                  min={0.5}
                  max={60}
                  step={0.5}
                  value={targetSpeed}
                  onChange={(v) => setTargetSpeed(v ?? 0)}
                  style={{ width: '100%' }}
                />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={3}>
              <Form.Item label="加速度 m/s²">
                <InputNumber
                  className="mono-num"
                  min={0.1}
                  max={5}
                  step={0.1}
                  value={accel}
                  onChange={(v) => setAccel(v ?? 0)}
                  style={{ width: '100%' }}
                />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={3}>
              <Form.Item label="减速度 m/s²">
                <InputNumber
                  className="mono-num"
                  min={0.1}
                  max={5}
                  step={0.1}
                  value={decel}
                  onChange={(v) => setDecel(v ?? 0)}
                  style={{ width: '100%' }}
                />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={2}>
              <Form.Item label="终点停止 s">
                <InputNumber
                  className="mono-num"
                  min={0}
                  max={120}
                  step={1}
                  value={stopAtEnd}
                  onChange={(v) => setStopAtEnd(v ?? 0)}
                  style={{ width: '100%' }}
                />
              </Form.Item>
            </Col>
          </Row>

          <Space wrap>
            <Button type="primary" icon={<PlayCircleOutlined />} loading={loading} onClick={runPreview}>
              预览轨迹
            </Button>
            <Button icon={<SaveOutlined />} disabled={!preview} onClick={saveTrajectoryCsv}>
              保存轨迹 CSV
            </Button>
            <Button icon={<SaveOutlined />} onClick={saveProfile}>
              保存剖面
            </Button>
          </Space>

          {savedPath && (
            <Alert
              style={{ marginTop: 12 }}
              type="success"
              showIcon
              message={
                <Space wrap>
                  <span>轨迹文件已保存：</span>
                  <Text code className="mono-num">
                    {savedPath}
                  </Text>
                </Space>
              }
              action={
                <Button
                  size="small"
                  type="primary"
                  icon={<ExperimentOutlined />}
                  onClick={() => setPage('gnss')}
                >
                  去离线生成
                </Button>
              }
            />
          )}
        </Form>
      </Card>

      {templateId !== 'auto' && (
        <Card
          title="分阶段参数"
          size="small"
          extra={
            <Button size="small" icon={<PlusOutlined />} onClick={addPhase}>
              添加阶段
            </Button>
          }
        >
          <Table
            rowKey={(_, i) => String(i)}
            size="small"
            pagination={false}
            dataSource={phases}
            columns={[
              {
                title: '阶段',
                dataIndex: 'type',
                width: 120,
                render: (v: PhaseType, _r, i) => (
                  <Select
                    value={v}
                    style={{ width: 108 }}
                    options={PHASE_OPTIONS}
                    onChange={(nv) => updatePhase(i, { type: nv })}
                  />
                ),
              },
              {
                title: '时长 s',
                dataIndex: 'duration_s',
                width: 100,
                render: (v: number | undefined, _r, i) => (
                  <InputNumber
                    className="mono-num"
                    min={0}
                    step={0.5}
                    value={v}
                    placeholder="自动"
                    onChange={(nv) => updatePhase(i, { duration_s: nv ?? undefined })}
                    style={{ width: '100%' }}
                  />
                ),
              },
              {
                title: '目标速度 m/s',
                dataIndex: 'target_speed_mps',
                width: 120,
                render: (v: number | undefined, _r, i) => (
                  <InputNumber
                    className="mono-num"
                    min={0}
                    step={0.5}
                    value={v}
                    onChange={(nv) => updatePhase(i, { target_speed_mps: nv ?? undefined })}
                    style={{ width: '100%' }}
                  />
                ),
              },
              {
                title: '加速度',
                dataIndex: 'accel_mps2',
                width: 90,
                render: (v: number | undefined, _r, i) => (
                  <InputNumber
                    className="mono-num"
                    min={0.1}
                    step={0.1}
                    value={v}
                    onChange={(nv) => updatePhase(i, { accel_mps2: nv ?? undefined })}
                    style={{ width: '100%' }}
                  />
                ),
              },
              {
                title: '减速度',
                dataIndex: 'decel_mps2',
                width: 90,
                render: (v: number | undefined, _r, i) => (
                  <InputNumber
                    className="mono-num"
                    min={0.1}
                    step={0.1}
                    value={v}
                    onChange={(nv) => updatePhase(i, { decel_mps2: nv ?? undefined })}
                    style={{ width: '100%' }}
                  />
                ),
              },
              {
                title: '停止 s',
                dataIndex: 'stop_s',
                width: 90,
                render: (v: number | undefined, _r, i) => (
                  <InputNumber
                    className="mono-num"
                    min={0}
                    step={0.5}
                    value={v}
                    onChange={(nv) => updatePhase(i, { stop_s: nv ?? undefined })}
                    style={{ width: '100%' }}
                  />
                ),
              },
              {
                title: '',
                width: 50,
                render: (_v, _r, i) => (
                  <Button
                    type="text"
                    danger
                    icon={<DeleteOutlined />}
                    onClick={() => setPhases((prev) => prev.filter((_, j) => j !== i))}
                  />
                ),
              },
            ]}
          />
        </Card>
      )}

      {preview ? (
        <>
          <Row gutter={[16, 16]}>
            <Col xs={12} lg={6}>
              <StatCard
                title="轨迹距离"
                value={(preview.distance_m / 1000).toFixed(2)}
                suffix="km"
                tone="primary"
                icon={<EnvironmentOutlined />}
                meta={<span className="mono-num">{Math.round(preview.distance_m)} m</span>}
              />
            </Col>
            <Col xs={12} lg={6}>
              <StatCard
                title="总时长"
                value={preview.duration_s.toFixed(1)}
                suffix="s"
                tone="default"
                icon={<ClockCircleOutlined />}
                meta={<span className="mono-num">约 {(preview.duration_s / 60).toFixed(1)} min</span>}
              />
            </Col>
            <Col xs={12} lg={6}>
              <StatCard
                title="采样点数"
                value={preview.points.length}
                suffix="pts"
                tone="success"
                icon={<DotChartOutlined />}
                meta="10 Hz 采样率"
              />
            </Col>
            <Col xs={12} lg={6}>
              <StatCard
                title="最高速度"
                value={maxSpeedMps.toFixed(2)}
                suffix="m/s"
                tone="warning"
                icon={<DashboardOutlined />}
                meta={<span className="mono-num">{(maxSpeedMps * 3.6).toFixed(1)} km/h</span>}
              />
            </Col>
          </Row>

          <Card
            title="速度曲线"
            size="small"
            extra={
              uniquePhases.length ? (
                <Space size={4} wrap>
                  <Text type="secondary" style={{ fontSize: 12 }}>
                    包含阶段：
                  </Text>
                  {uniquePhases.map((ph) => (
                    <Tag key={ph} color="blue" style={{ marginInlineEnd: 0 }}>
                      {ph}
                    </Tag>
                  ))}
                </Space>
              ) : null
            }
          >
            <SpeedChart data={preview.points} />
            {preview.warnings?.length ? (
              <Alert
                style={{ marginTop: 12 }}
                type="warning"
                showIcon
                message="校验警告"
                description={preview.warnings.join('; ')}
              />
            ) : null}
          </Card>
        </>
      ) : (
        <Card title="速度曲线" size="small">
          <Text type="secondary">选择路线和预设后点击「预览轨迹」，将显示关键运动指标与速度剖面图。</Text>
        </Card>
      )}

      <Card size="small" bodyStyle={{ padding: '4px 12px' }}>
        <Collapse
          ghost
          defaultActiveKey={[]}
          items={[
            {
              key: 'presets',
              label: `预设参数参考表（${presets.length} 种车型/运动体）`,
              children: (
                <Table
                  rowKey="id"
                  size="small"
                  pagination={false}
                  dataSource={presets}
                  columns={[
                    { title: '预设', dataIndex: 'name', key: 'name' },
                    {
                      title: '目标速度 m/s',
                      dataIndex: 'target_speed_mps',
                      key: 'v',
                      render: (v: number) => <span className="mono-num">{v.toFixed(1)}</span>,
                    },
                    {
                      title: '加速度 m/s²',
                      dataIndex: 'accel_mps2',
                      key: 'a',
                      render: (v: number) => <span className="mono-num">{v.toFixed(2)}</span>,
                    },
                    {
                      title: '减速度 m/s²',
                      dataIndex: 'decel_mps2',
                      key: 'd',
                      render: (v: number) => <span className="mono-num">{v.toFixed(2)}</span>,
                    },
                    {
                      title: '横向加速度',
                      dataIndex: 'max_lat_accel',
                      key: 'lat',
                      render: (v: number) => <span className="mono-num">{v.toFixed(1)}</span>,
                    },
                    {
                      title: '偏航率 °/s',
                      dataIndex: 'max_yaw_rate_dps',
                      key: 'yaw',
                      render: (v: number) => <span className="mono-num">{v.toFixed(0)}</span>,
                    },
                  ]}
                />
              ),
            },
          ]}
        />
      </Card>
    </Space>
  )
}
