import { useEffect, useMemo, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Descriptions,
  Form,
  InputNumber,
  Row,
  Select,
  Space,
  Statistic,
  Tag,
  Typography,
  message,
} from 'antd'
import { PlayCircleOutlined, SaveOutlined } from '@ant-design/icons'
import SpeedChart from '../components/SpeedChart'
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

const { Text } = Typography

export default function Motion() {
  const [routes, setRoutes] = useState<RouteItem[]>([])
  const [presets, setPresets] = useState<MotionPreset[]>([])
  const [routeId, setRouteId] = useState<string>()
  const [presetId, setPresetId] = useState<string>()
  const [targetSpeed, setTargetSpeed] = useState(12)
  const [accel, setAccel] = useState(1.2)
  const [decel, setDecel] = useState(2.0)
  const [stopAtEnd, setStopAtEnd] = useState(0)
  const [preview, setPreview] = useState<TrajectoryResponse | null>(null)
  const [lastRequest, setLastRequest] = useState<TrajectoryRequest | null>(null)
  const [savedPath, setSavedPath] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    getRoutes().then(setRoutes).catch(() => setRoutes([]))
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

  const runPreview = async () => {
    if (!route) {
      message.warning('先选择一条已保存路线')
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
          name: `preview-${presetId ?? 'custom'}`,
          preset: presetId ?? 'car_city',
          target_speed_mps: targetSpeed,
          accel_mps2: accel,
          decel_mps2: decel,
          stop_at_end_s: stopAtEnd,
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
          name: `profile-${presetId ?? 'custom'}`,
          preset: presetId ?? 'car_city',
          target_speed_mps: targetSpeed,
          accel_mps2: accel,
          decel_mps2: decel,
          stop_at_end_s: stopAtEnd,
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
      {error && <Alert type="error" showIcon message="预览失败" description={error} />}

      <Card title="运动配置">
        <Form layout="vertical">
          <Row gutter={16}>
            <Col xs={24} md={12} xl={6}>
              <Form.Item label="路线">
                <Select
                  placeholder="选择已保存路线"
                  value={routeId}
                  onChange={setRouteId}
                  options={routes.map((r) => ({
                    value: r.id,
                    label: `${r.name ?? r.id} (${(r.distance_m / 1000).toFixed(2)} km)`,
                  }))}
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={12} xl={6}>
              <Form.Item label="预设">
                <Select
                  value={presetId}
                  onChange={setPresetId}
                  options={presets.map((p) => ({ value: p.id, label: p.name }))}
                />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={3}>
              <Form.Item label="目标速度 m/s">
                <InputNumber min={0.5} max={60} step={0.5} value={targetSpeed} onChange={(v) => setTargetSpeed(v ?? 0)} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={3}>
              <Form.Item label="加速度 m/s²">
                <InputNumber min={0.1} max={5} step={0.1} value={accel} onChange={(v) => setAccel(v ?? 0)} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={3}>
              <Form.Item label="减速度 m/s²">
                <InputNumber min={0.1} max={5} step={0.1} value={decel} onChange={(v) => setDecel(v ?? 0)} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={3}>
              <Form.Item label="终点停止 s">
                <InputNumber min={0} max={120} step={1} value={stopAtEnd} onChange={(v) => setStopAtEnd(v ?? 0)} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Space>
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
        </Form>
      </Card>

      <Card title="速度曲线">
        {preview ? (
          <>
            <Row gutter={16} style={{ marginBottom: 12 }}>
              <Col span={8}>
                <Statistic title="距离" value={preview.distance_m / 1000} precision={2} suffix="km" />
              </Col>
              <Col span={8}>
                <Statistic title="时长" value={preview.duration_s} precision={1} suffix="s" />
              </Col>
              <Col span={8}>
                <Statistic title="采样点" value={preview.points.length} />
              </Col>
            </Row>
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
            <Descriptions size="small" column={4} style={{ marginTop: 12 }}>
              {Array.from(new Set(preview.points.map((p) => p.phase))).map((ph) => (
                <Descriptions.Item key={ph} label="阶段">
                  <Tag>{ph}</Tag>
                </Descriptions.Item>
              ))}
            </Descriptions>
          </>
        ) : (
          <Text type="secondary">选择路线和预设后点击“预览轨迹”。</Text>
        )}
      </Card>
    </Space>
  )
}
