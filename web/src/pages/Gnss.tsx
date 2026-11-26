import { useEffect, useMemo, useState } from 'react'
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
  Table,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd'
import { PlayCircleOutlined, ReloadOutlined, SaveOutlined } from '@ant-design/icons'
import { useAppStore } from '../store/appStore'
import {
  createJob,
  getEphemeris,
  getGnssCapabilities,
  getQuickDefaults,
  getTrajectories,
  resetSignalProfile,
  startJob,
  updateSignalProfile,
  type EphemerisMeta,
  type GnssCapabilities,
  type GnssSignal,
  type SignalProfile,
  type TrajectoryMeta,
} from '../lib/api'

const { Text } = Typography

/** Constellation order/labels for the grouped signal dropdown. */
const SIGNAL_SYSTEM_ORDER = ['GPS', 'Galileo', 'BeiDou', 'GLONASS', 'QZSS', 'NavIC', 'SBAS']
const SIGNAL_SYSTEM_LABEL: Record<string, string> = {
  GPS: 'GPS',
  Galileo: 'Galileo',
  BeiDou: 'BeiDou 北斗',
  GLONASS: 'GLONASS',
  QZSS: 'QZSS',
}

export default function Gnss() {
  const [eph, setEph] = useState<EphemerisMeta[]>([])
  const [trajectories, setTrajectories] = useState<TrajectoryMeta[]>([])
  const [caps, setCaps] = useState<GnssCapabilities | null>(null)
  const [profiles, setProfiles] = useState<Record<string, SignalProfile>>({})
  const [profileSaving, setProfileSaving] = useState(false)
  const [profileResetting, setProfileResetting] = useState(false)
  const [form] = Form.useForm()
  const [loading, setLoading] = useState(false)
  const staticPoint = useAppStore((s) => s.staticPoint)
  const selectedSignal =
    (Form.useWatch('signal', form) as string | undefined) ?? 'GPS L1 C/A'
  const activeProfile = profiles[selectedSignal]

  useEffect(() => {
    getEphemeris()
      .then((items) => {
        setEph(items)
        if (items[0]) form.setFieldsValue({ rinex: items[0].path })
      })
      .catch(() => setEph([]))
    getTrajectories().then(setTrajectories).catch(() => setTrajectories([]))
    getGnssCapabilities().then(setCaps).catch(() => setCaps(null))
    getQuickDefaults()
      .then((doc) => setProfiles(doc.signal_profiles ?? {}))
      .catch(() => setProfiles({}))
  }, [form])

  // When the constellation/sub-protocol changes, load that signal's saved
  // defaults into the editable fields (fs/freq/CN0/gain/attenuation/duration).
  useEffect(() => {
    const profile = profiles[selectedSignal]
    const info = caps?.signals.find((s) => `${s.system} ${s.signal}` === selectedSignal)
    if (!profile) return
    form.setFieldsValue({
      fs: profile.fs,
      cn0: profile.cn0,
      duration: profile.duration_s,
      gain: profile.gain,
      atten_db: profile.atten_db,
      max_sat: profile.max_sat,
      gal_max_sat: profile.gal_max_sat,
      bds_max_sat: profile.bds_max_sat,
      ...(info ? { freq: info.freq_mhz * 1e6 } : {}),
    })
  }, [selectedSignal, profiles, caps, form])

  useEffect(() => {
    if (staticPoint) {
      form.setFieldsValue({
        lat: staticPoint.lat,
        lon: staticPoint.lon,
        alt: staticPoint.alt,
      })
    }
  }, [staticPoint, form])

  const signalGroups = useMemo(() => {
    const bySystem = new Map<string, GnssSignal[]>()
    for (const s of caps?.signals ?? []) {
      const list = bySystem.get(s.system)
      if (list) list.push(s)
      else bySystem.set(s.system, [s])
    }
    const rank = (system: string) => {
      const index = SIGNAL_SYSTEM_ORDER.indexOf(system)
      return index < 0 ? 99 : index
    }
    return [...bySystem.entries()]
      .sort((a, b) => rank(a[0]) - rank(b[0]))
      .map(([system, signals]) => ({
        label: SIGNAL_SYSTEM_LABEL[system] ?? system,
        options: signals.map((s) => ({
          value: `${s.system} ${s.signal}`,
          label: `${s.signal}${s.status === 'implemented' ? '' : '（规划中）'}`,
          disabled: s.status !== 'implemented',
        })),
      }))
  }, [caps])

  const saveProfile = async () => {
    const v = form.getFieldsValue(true)
    setProfileSaving(true)
    try {
      const updated = await updateSignalProfile(selectedSignal, {
        fs: v.fs,
        cn0: v.cn0,
        gain: v.gain,
        atten_db: v.atten_db,
        duration_s: v.duration,
        max_sat: v.max_sat,
        gal_max_sat: v.gal_max_sat,
        bds_max_sat: v.bds_max_sat,
      })
      setProfiles((prev) => ({ ...prev, [selectedSignal]: updated }))
      message.success(`已保存 ${selectedSignal} 的默认参数`)
    } catch (e) {
      message.error(String(e))
    } finally {
      setProfileSaving(false)
    }
  }

  const resetProfile = async () => {
    setProfileResetting(true)
    try {
      const restored = await resetSignalProfile(selectedSignal)
      setProfiles((prev) => ({ ...prev, [selectedSignal]: restored }))
      message.success(`已恢复 ${selectedSignal} 的内置默认参数`)
    } catch (e) {
      message.error(String(e))
    } finally {
      setProfileResetting(false)
    }
  }

  const submit = async () => {
    const v = await form.validateFields()
    const extra = form.getFieldsValue(true)
    setLoading(true)
    try {
      const job = await createJob({
        name: v.name,
        signal: v.signal,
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
        max_sat: extra.max_sat,
        gal_max_sat: extra.gal_max_sat,
        bds_max_sat: extra.bds_max_sat,
        gain: v.gain,
        atten_db: v.atten_db,
        trajectory: v.trajectory ?? null,
      })
      await startJob(job.id)
      message.success(`任务已启动：${job.id}，去「任务管理」查看进度`)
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
        message="选择星座/信号后会自动带出该信号的默认参数；可修改增益、衰减、采样率、CN0 等并保存为该信号的默认值。"
      />
      {staticPoint && (
        <Alert
          type="success"
          showIcon
          message={`已从地图静态点填入：${staticPoint.lat.toFixed(6)}, ${staticPoint.lon.toFixed(6)}, ${staticPoint.alt.toFixed(1)} m`}
        />
      )}
      <Card title="GNSS 场景参数">
        <Form
          form={form}
          layout="vertical"
          initialValues={{
            name: 'gps-l1-demo',
            signal: 'GPS L1 C/A',
            start: '2022-01-01T00:00:00Z',
            duration: 30,
            fs: 5000000,
            freq: 1575420000,
            lat: -1.2864,
            lon: 36.8172,
            alt: 1795,
            cn0: 45,
            elev_mask: 5,
            gain: 85,
            atten_db: 0,
          }}
        >
          <Row gutter={16}>
            <Col xs={24} md={12} xl={4}>
              <Form.Item name="name" label="任务名" rules={[{ required: true }]}>
                <Input />
              </Form.Item>
            </Col>
            <Col xs={24} md={12} xl={5}>
              <Form.Item name="signal" label="信号" initialValue="GPS L1 C/A">
                <Select
                  showSearch
                  optionFilterProp="label"
                  options={signalGroups}
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={12} xl={9}>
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
            <Col xs={24} md={12} xl={6}>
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
          <Row gutter={16} align="bottom">
            <Col xs={12} md={6} xl={4}>
              <Form.Item
                name="gain"
                label="发射增益 dB"
                tooltip="B210 发射增益；任务台会自动套用该信号的默认值"
              >
                <InputNumber min={0} max={89.75} step={0.25} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6} xl={4}>
              <Form.Item
                name="atten_db"
                label="数字衰减 dB"
                tooltip="生成时施加的数字回退，避免近距离接收机前端饱和"
              >
                <InputNumber min={0} max={90} step={0.5} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={12} xl={12}>
              <Form.Item label="信号默认参数">
                <Space wrap>
                  <Button
                    icon={<SaveOutlined />}
                    loading={profileSaving}
                    onClick={saveProfile}
                  >
                    保存为 {selectedSignal} 默认
                  </Button>
                  <Button
                    icon={<ReloadOutlined />}
                    loading={profileResetting}
                    onClick={resetProfile}
                  >
                    恢复内置默认
                  </Button>
                  <Tooltip title="保存后任务台会自动套用该信号的采样率、增益、衰减、CN0 等参数">
                    <Text type="secondary" style={{ fontSize: 11.5 }}>
                      任务台自动套用
                    </Text>
                  </Tooltip>
                </Space>
              </Form.Item>
            </Col>
          </Row>
          {activeProfile && (
            <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginBottom: 10 }}>
              {activeProfile.modulation} · {activeProfile.note}
            </Text>
          )}
          <Button type="primary" icon={<PlayCircleOutlined />} loading={loading} onClick={submit}>
            生成 IQ 任务
          </Button>
          <Text type="secondary" style={{ marginLeft: 12 }}>
            生成后到「任务管理」查看进度；发射请在「任务台」一键完成。
          </Text>
        </Form>
      </Card>

      <Card title="GNSS 系统支持矩阵">
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 12 }}
          message={caps?.note ?? '正在加载能力矩阵…'}
        />
        <Table
          rowKey={(r) => `${r.system}-${r.signal}`}
          size="small"
          pagination={{ pageSize: 12, showSizeChanger: false }}
          dataSource={caps?.signals ?? []}
          columns={[
            { title: '系统', dataIndex: 'system', key: 'system', width: 100 },
            { title: '信号', dataIndex: 'signal', key: 'signal', width: 110 },
            { title: '频段', dataIndex: 'band', key: 'band', width: 80 },
            {
              title: '频点 MHz',
              dataIndex: 'freq_mhz',
              key: 'freq',
              width: 100,
              render: (v: number) => v.toFixed(3),
            },
            { title: '调制', dataIndex: 'modulation', key: 'modulation' },
            {
              title: '最小 Fs',
              dataIndex: 'min_fs_msps',
              key: 'fs',
              width: 90,
              render: (v: number) => `${v} Msps`,
            },
            {
              title: '状态',
              dataIndex: 'status',
              key: 'status',
              width: 120,
              render: (s: string) =>
                s === 'implemented' ? (
                  <Tag color="success">已实现（Demo）</Tag>
                ) : (
                  <Tag color="warning">规划中</Tag>
                ),
            },
            { title: '备注', dataIndex: 'note', key: 'note' },
          ]}
        />
      </Card>
    </Space>
  )
}
