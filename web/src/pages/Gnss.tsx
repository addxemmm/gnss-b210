import { useEffect, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Form,
  Input,
  InputNumber,
  Row,
  Select,
  Space,
  Typography,
  message,
} from 'antd'
import { PlayCircleOutlined } from '@ant-design/icons'
import {
  createJob,
  getEphemeris,
  getTrajectories,
  startJob,
  type EphemerisMeta,
  type TrajectoryMeta,
} from '../lib/api'

const { Text } = Typography

export default function Gnss() {
  const [eph, setEph] = useState<EphemerisMeta[]>([])
  const [trajectories, setTrajectories] = useState<TrajectoryMeta[]>([])
  const [form] = Form.useForm()
  const [loading, setLoading] = useState(false)

  useEffect(() => {
    getEphemeris().then(setEph).catch(() => setEph([]))
    getTrajectories().then(setTrajectories).catch(() => setTrajectories([]))
  }, [])

  const submit = async () => {
    const v = await form.validateFields()
    setLoading(true)
    try {
      const job = await createJob({
        name: v.name,
        rinex: v.rinex,
        start: v.start,
        duration_s: v.duration,
        fs: v.fs,
        freq: v.freq,
        lat: v.lat,
        lon: v.lon,
        alt: v.alt,
        cn0: v.cn0,
        elev_mask: v.elev_mask,
        trajectory: v.trajectory ?? null,
      })
      await startJob(job.id)
      message.success(`任务已启动：${job.id}，去“任务 / 发射”查看进度`)
    } catch (e) {
      message.error(String(e))
    } finally {
      setLoading(false)
    }
  }

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <Alert
        type="info"
        showIcon
        message="Demo 范围：GPS L1 C/A、5 Msps、单频；信号由自研 Rust 核心生成，B210 回放由自研 C++ 发射器完成。"
      />
      <Card title="GNSS 场景参数">
        <Form
          form={form}
          layout="vertical"
          initialValues={{
            name: 'gps-l1-demo',
            start: '2022-01-01T00:00:00Z',
            duration: 30,
            fs: 5000000,
            freq: 1575420000,
            lat: 31.2304,
            lon: 121.4737,
            alt: 10,
            cn0: 45,
            elev_mask: 5,
          }}
        >
          <Row gutter={16}>
            <Col xs={24} md={12} xl={6}>
              <Form.Item name="name" label="任务名" rules={[{ required: true }]}>
                <Input />
              </Form.Item>
            </Col>
            <Col xs={24} md={12} xl={10}>
              <Form.Item name="rinex" label="星历（RINEX）" rules={[{ required: true }]}>
                <Select
                  placeholder={eph.length ? '选择星历' : '先到“星历”页上传'}
                  options={eph.map((e) => ({
                    value: e.path,
                    label: `${e.filename} (${e.rinex_version}, ${e.records_approx} 条)`,
                  }))}
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={12} xl={8}>
              <Form.Item name="start" label="开始时间（UTC）" rules={[{ required: true }]}>
                <Input placeholder="2022-01-01T00:00:00Z" />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12} xl={8}>
              <Form.Item name="trajectory" label="轨迹（可选）">
                <Select
                  allowClear
                  placeholder="静态点；或选择“运动剖面”保存的轨迹"
                  options={trajectories.map((t) => ({
                    value: t.path,
                    label: `${t.id} · ${t.points} 点 · ${(t.distance_m / 1000).toFixed(2)} km`,
                  }))}
                />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6} xl={4}>
              <Form.Item name="duration" label="时长 s">
                <InputNumber min={1} max={600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={4}>
              <Form.Item name="fs" label="采样率 Hz">
                <InputNumber min={2000000} max={61440000} step={100000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={4}>
              <Form.Item name="freq" label="中心频率 Hz">
                <InputNumber min={50000000} max={6000000000} step={1000000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={4}>
              <Form.Item name="cn0" label="CN0 dBHz">
                <InputNumber min={20} max={60} step={1} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={4}>
              <Form.Item name="elev_mask" label="仰角掩码 °">
                <InputNumber min={0} max={90} step={1} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={8} xl={5}>
              <Form.Item name="lat" label="纬度">
                <InputNumber min={-90} max={90} step={0.000001} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item name="lon" label="经度">
                <InputNumber min={-180} max={180} step={0.000001} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item name="alt" label="海拔 m">
                <InputNumber step={1} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Button type="primary" icon={<PlayCircleOutlined />} loading={loading} onClick={submit}>
            生成 IQ 任务
          </Button>
          <Text type="secondary" style={{ marginLeft: 12 }}>
            生成后到“任务 / 发射”启动/查看日志；发射默认 dry-run。
          </Text>
        </Form>
      </Card>
    </Space>
  )
}
