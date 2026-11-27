import { useEffect, useMemo, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Divider,
  Empty,
  Form,
  Input,
  InputNumber,
  Row,
  Segmented,
  Select,
  Space,
  Switch,
  Table,
  Tabs,
  Tag,
  Typography,
  message,
} from 'antd'
import {
  CheckCircleOutlined,
  ClockCircleOutlined,
  ExperimentOutlined,
  GlobalOutlined,
  PlayCircleOutlined,
  ReloadOutlined,
  SaveOutlined,
  UnorderedListOutlined,
} from '@ant-design/icons'
import PageHeader from '../components/common/PageHeader'
import StatCard from '../components/common/StatCard'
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
import {
  CONSTELLATION_META,
  SIGNAL_SYSTEM_LABEL,
  SIGNAL_SYSTEM_ORDER,
  fmtRateMsps,
} from '../lib/format'
import { useAppStore } from '../store/appStore'

const { Text } = Typography

type FilterSystem = 'ALL' | 'GPS' | 'Galileo' | 'BeiDou' | 'GLONASS' | 'QZSS' | 'OTHER'

const MAIN_SYSTEMS = new Set(['GPS', 'Galileo', 'BeiDou', 'GLONASS', 'QZSS'])

export default function Gnss() {
  const [eph, setEph] = useState<EphemerisMeta[]>([])
  const [trajectories, setTrajectories] = useState<TrajectoryMeta[]>([])
  const [caps, setCaps] = useState<GnssCapabilities | null>(null)
  const [profiles, setProfiles] = useState<Record<string, SignalProfile>>({})

  const [systemFilter, setSystemFilter] = useState<FilterSystem>('ALL')
  const [editingSignal, setEditingSignal] = useState<string>('GPS L1 C/A')
  const [profileSaving, setProfileSaving] = useState(false)
  const [profileResetting, setProfileResetting] = useState(false)

  const [profileForm] = Form.useForm()
  const [jobForm] = Form.useForm()
  const [loading, setLoading] = useState(false)
  const [createdJobId, setCreatedJobId] = useState<string | null>(null)

  const staticPoint = useAppStore((s) => s.staticPoint)
  const setPage = useAppStore((s) => s.setPage)

  const jobSelectedSignal =
    (Form.useWatch('signal', jobForm) as string | undefined) ?? 'GPS L1 C/A'
  const jobActiveProfile = profiles[jobSelectedSignal]
  const editingProfile = profiles[editingSignal]
  const editingSignalInfo = useMemo(
    () => caps?.signals.find((s) => `${s.system} ${s.signal}` === editingSignal),
    [caps, editingSignal],
  )

  useEffect(() => {
    getEphemeris()
      .then((items) => {
        setEph(items)
        if (items[0]) jobForm.setFieldsValue({ rinex: items[0].path })
      })
      .catch(() => setEph([]))
    getTrajectories().then(setTrajectories).catch(() => setTrajectories([]))
    getGnssCapabilities().then(setCaps).catch(() => setCaps(null))
    getQuickDefaults()
      .then((doc) => setProfiles(doc.signal_profiles ?? {}))
      .catch(() => setProfiles({}))
  }, [jobForm])

  // Sync Tab 1 signal profile editor form when editingSignal or profiles changes.
  useEffect(() => {
    const p = profiles[editingSignal]
    if (!p) return
    profileForm.setFieldsValue({
      fs: p.fs,
      cn0: p.cn0,
      gain: p.gain,
      atten_db: p.atten_db,
      duration_s: p.duration_s,
      max_sat: p.max_sat,
      gal_max_sat: p.gal_max_sat,
      bds_max_sat: p.bds_max_sat,
      route_hold_s: p.route_hold_s,
      loop: p.loop,
    })
  }, [editingSignal, profiles, profileForm])

  // Sync Tab 2 job form defaults when selected signal changes.
  useEffect(() => {
    const profile = profiles[jobSelectedSignal]
    const info = caps?.signals.find((s) => `${s.system} ${s.signal}` === jobSelectedSignal)
    if (!profile) return
    jobForm.setFieldsValue({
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
  }, [jobSelectedSignal, profiles, caps, jobForm])

  useEffect(() => {
    if (staticPoint) {
      jobForm.setFieldsValue({
        lat: staticPoint.lat,
        lon: staticPoint.lon,
        alt: staticPoint.alt,
      })
    }
  }, [staticPoint, jobForm])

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

  const kpiStats = useMemo(() => {
    const list = caps?.signals ?? []
    const implemented = list.filter((s) => s.status === 'implemented').length
    const planned = list.filter((s) => s.status !== 'implemented').length
    const systems = new Set(list.map((s) => s.system)).size
    return { implemented, planned, systems }
  }, [caps])

  const filteredSignals = useMemo(() => {
    const list = caps?.signals ?? []
    if (systemFilter === 'ALL') return list
    if (systemFilter === 'OTHER') return list.filter((s) => !MAIN_SYSTEMS.has(s.system))
    return list.filter((s) => s.system === systemFilter)
  }, [caps, systemFilter])

  const saveEditingProfile = async () => {
    const v = await profileForm.validateFields()
    setProfileSaving(true)
    try {
      const updated = await updateSignalProfile(editingSignal, {
        fs: v.fs,
        cn0: v.cn0,
        gain: v.gain,
        atten_db: v.atten_db,
        duration_s: v.duration_s,
        max_sat: v.max_sat,
        gal_max_sat: v.gal_max_sat,
        bds_max_sat: v.bds_max_sat,
        route_hold_s: v.route_hold_s,
        loop: Boolean(v.loop),
      })
      setProfiles((prev) => ({ ...prev, [editingSignal]: updated }))
      message.success(`已保存 ${editingSignal} 的默认参数`)
    } catch (e) {
      message.error(e instanceof Error ? e.message : String(e))
    } finally {
      setProfileSaving(false)
    }
  }

  const resetEditingProfile = async () => {
    setProfileResetting(true)
    try {
      const restored = await resetSignalProfile(editingSignal)
      setProfiles((prev) => ({ ...prev, [editingSignal]: restored }))
      message.success(`已恢复 ${editingSignal} 的内置默认参数`)
    } catch (e) {
      message.error(e instanceof Error ? e.message : String(e))
    } finally {
      setProfileResetting(false)
    }
  }

  const submitJob = async () => {
    const v = await jobForm.validateFields()
    const extra = jobForm.getFieldsValue(true)
    setLoading(true)
    setCreatedJobId(null)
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
      setCreatedJobId(job.id)
      message.success(`任务已启动：${job.id}`)
    } catch (e) {
      message.error(e instanceof Error ? e.message : String(e))
    } finally {
      setLoading(false)
    }
  }

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <PageHeader
        icon={<ExperimentOutlined />}
        title="信号与离线生成"
        subtitle="管理各星座信号的默认射频/采样参数库，或创建可追踪、可归档的离线 IQ 基带生成任务。"
      />

      <Tabs
        defaultActiveKey="library"
        items={[
          {
            key: 'library',
            label: '信号库与默认配置',
            children: (
              <Space direction="vertical" size="middle" style={{ width: '100%' }}>
                <Row gutter={[16, 16]}>
                  <Col xs={24} md={8}>
                    <StatCard
                      title="已实现信号"
                      value={kpiStats.implemented}
                      suffix="种"
                      tone="success"
                      icon={<CheckCircleOutlined />}
                      meta="可直接用于实时发射与离线 IQ 生成"
                      loading={!caps}
                    />
                  </Col>
                  <Col xs={24} md={8}>
                    <StatCard
                      title="规划中信号"
                      value={kpiStats.planned}
                      suffix="种"
                      tone="warning"
                      icon={<ClockCircleOutlined />}
                      meta="后续版本逐步接入的调制频段"
                      loading={!caps}
                    />
                  </Col>
                  <Col xs={24} md={8}>
                    <StatCard
                      title="覆盖星座系统"
                      value={kpiStats.systems}
                      suffix="个"
                      tone="primary"
                      icon={<GlobalOutlined />}
                      meta={caps?.note ?? '加载中…'}
                      loading={!caps}
                    />
                  </Col>
                </Row>

                <Row gutter={[16, 16]} align="top">
                  <Col xs={24} xl={15}>
                    <Card
                      title="GNSS 信号能力矩阵"
                      size="small"
                      extra={
                        <Segmented
                          size="small"
                          value={systemFilter}
                          onChange={(v) => setSystemFilter(v as FilterSystem)}
                          options={[
                            { label: '全部', value: 'ALL' },
                            { label: 'GPS', value: 'GPS' },
                            { label: 'Galileo', value: 'Galileo' },
                            { label: 'BeiDou', value: 'BeiDou' },
                            { label: 'GLONASS', value: 'GLONASS' },
                            { label: 'QZSS', value: 'QZSS' },
                            { label: '其他', value: 'OTHER' },
                          ]}
                        />
                      }
                    >
                      <Table
                        rowKey={(r) => `${r.system}-${r.signal}`}
                        size="small"
                        loading={!caps}
                        pagination={{ pageSize: 12, showSizeChanger: false }}
                        dataSource={filteredSignals}
                        onRow={(record) => ({
                          onClick: () => {
                            if (record.status === 'implemented') {
                              setEditingSignal(`${record.system} ${record.signal}`)
                            } else {
                              message.info(`${record.system} ${record.signal} 尚在规划中，暂不可配置默认参数`)
                            }
                          },
                          style: {
                            cursor: record.status === 'implemented' ? 'pointer' : 'not-allowed',
                            background:
                              `${record.system} ${record.signal}` === editingSignal
                                ? '#eff6ff'
                                : undefined,
                          },
                        })}
                        columns={[
                          {
                            title: '系统',
                            dataIndex: 'system',
                            key: 'system',
                            width: 110,
                            render: (sys: string) => {
                              const meta = CONSTELLATION_META[sys]
                              return (
                                <Space size={6}>
                                  <span className={`signal-dot ${meta?.dot ?? ''}`} />
                                  <Text strong={sys === 'GPS' || sys === 'Galileo' || sys === 'BeiDou'}>
                                    {sys}
                                  </Text>
                                </Space>
                              )
                            },
                          },
                          {
                            title: '信号',
                            dataIndex: 'signal',
                            key: 'signal',
                            width: 115,
                            render: (sig: string, row: GnssSignal) => (
                              <Text strong={`${row.system} ${sig}` === editingSignal}>{sig}</Text>
                            ),
                          },
                          { title: '频段', dataIndex: 'band', key: 'band', width: 70 },
                          {
                            title: '频点 MHz',
                            dataIndex: 'freq_mhz',
                            key: 'freq',
                            width: 100,
                            render: (v: number) => <span className="mono-num">{v.toFixed(3)}</span>,
                          },
                          { title: '调制', dataIndex: 'modulation', key: 'modulation' },
                          {
                            title: '最小 Fs',
                            dataIndex: 'min_fs_msps',
                            key: 'fs',
                            width: 92,
                            render: (v: number) => <span className="mono-num">{v} Msps</span>,
                          },
                          {
                            title: '状态',
                            dataIndex: 'status',
                            key: 'status',
                            width: 90,
                            render: (s: string) =>
                              s === 'implemented' ? (
                                <Tag color="success">已实现</Tag>
                              ) : (
                                <Tag color="default">规划中</Tag>
                              ),
                          },
                          { title: '备注', dataIndex: 'note', key: 'note', ellipsis: true },
                        ]}
                      />
                    </Card>
                  </Col>

                  <Col xs={24} xl={9}>
                    <Card
                      title={
                        <Space size={8}>
                          <span>默认参数编辑器</span>
                          <Tag color="blue">{editingSignal}</Tag>
                        </Space>
                      }
                      size="small"
                    >
                      {editingProfile ? (
                        <Form form={profileForm} layout="vertical" size="small">
                          {editingSignalInfo && (
                            <div
                              style={{
                                padding: '8px 10px',
                                marginBottom: 12,
                                borderRadius: 8,
                                background: '#f8fafc',
                                border: '1px solid var(--border-subtle)',
                                fontSize: 12,
                              }}
                            >
                              <Space wrap size={8}>
                                <Text strong>{editingSignalInfo.band}</Text>
                                <Text className="mono-num">
                                  {editingSignalInfo.freq_mhz.toFixed(3)} MHz
                                </Text>
                                <Text type="secondary">{editingProfile.modulation}</Text>
                              </Space>
                              {editingProfile.note && (
                                <div style={{ color: 'var(--text-muted)', marginTop: 4 }}>
                                  {editingProfile.note}
                                </div>
                              )}
                            </div>
                          )}

                          <Row gutter={12}>
                            <Col span={12}>
                              <Form.Item
                                name="fs"
                                label="采样率 Hz"
                                tooltip={fmtRateMsps(editingProfile.fs)}
                                rules={[{ required: true }]}
                              >
                                <InputNumber
                                  className="mono-num"
                                  min={2000000}
                                  max={61440000}
                                  step={100000}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={12}>
                              <Form.Item name="duration_s" label="默认时长 s" rules={[{ required: true }]}>
                                <InputNumber
                                  className="mono-num"
                                  min={1}
                                  max={600}
                                  step={5}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={12}>
                              <Form.Item name="cn0" label="CN0 dBHz" rules={[{ required: true }]}>
                                <InputNumber
                                  className="mono-num"
                                  min={20}
                                  max={60}
                                  step={1}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={12}>
                              <Form.Item name="gain" label="发射增益 dB" rules={[{ required: true }]}>
                                <InputNumber
                                  className="mono-num"
                                  min={0}
                                  max={89.75}
                                  step={0.25}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={12}>
                              <Form.Item name="atten_db" label="数字衰减 dB" rules={[{ required: true }]}>
                                <InputNumber
                                  className="mono-num"
                                  min={0}
                                  max={90}
                                  step={0.5}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={12}>
                              <Form.Item name="route_hold_s" label="路线驻留 s">
                                <InputNumber
                                  className="mono-num"
                                  min={0}
                                  max={300}
                                  step={1}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={8}>
                              <Form.Item name="max_sat" label="GPS 最大星数">
                                <InputNumber
                                  className="mono-num"
                                  min={1}
                                  max={32}
                                  step={1}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={8}>
                              <Form.Item name="gal_max_sat" label="Galileo 星数">
                                <InputNumber
                                  className="mono-num"
                                  min={1}
                                  max={32}
                                  step={1}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={8}>
                              <Form.Item name="bds_max_sat" label="BeiDou 星数">
                                <InputNumber
                                  className="mono-num"
                                  min={1}
                                  max={32}
                                  step={1}
                                  style={{ width: '100%' }}
                                />
                              </Form.Item>
                            </Col>
                            <Col span={24}>
                              <Form.Item name="loop" label="循环发射" valuePropName="checked">
                                <Switch checkedChildren="开启" unCheckedChildren="关闭" />
                              </Form.Item>
                            </Col>
                          </Row>

                          <Space wrap>
                            <Button
                              type="primary"
                              icon={<SaveOutlined />}
                              loading={profileSaving}
                              onClick={saveEditingProfile}
                            >
                              保存为该信号默认
                            </Button>
                            <Button
                              icon={<ReloadOutlined />}
                              loading={profileResetting}
                              onClick={resetEditingProfile}
                            >
                              恢复内置默认
                            </Button>
                          </Space>
                        </Form>
                      ) : (
                        <Empty
                          image={Empty.PRESENTED_IMAGE_SIMPLE}
                          description="请在左侧点击任意「已实现」信号以加载其默认参数"
                        />
                      )}
                    </Card>
                  </Col>
                </Row>
              </Space>
            ),
          },
          {
            key: 'offline',
            label: '离线 IQ 任务创建',
            children: (
              <Space direction="vertical" size="middle" style={{ width: '100%' }}>
                {staticPoint && (
                  <Alert
                    type="success"
                    showIcon
                    message={
                      <span className="mono-num">
                        已自动带入场景静态点：{staticPoint.lat.toFixed(6)},{' '}
                        {staticPoint.lon.toFixed(6)}, {staticPoint.alt.toFixed(1)} m
                      </span>
                    }
                  />
                )}

                {createdJobId && (
                  <Alert
                    type="success"
                    showIcon
                    message={
                      <span className="mono-num">
                        离线 IQ 生成任务已创建并启动：{createdJobId}
                      </span>
                    }
                    action={
                      <Button
                        size="small"
                        type="primary"
                        icon={<UnorderedListOutlined />}
                        onClick={() => setPage('jobs')}
                      >
                        前往任务管理
                      </Button>
                    }
                  />
                )}

                <Card title="离线基带参数" size="small">
                  <Form
                    form={jobForm}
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
                    <div className="section-label">1. 任务与星历</div>
                    <Row gutter={16}>
                      <Col xs={24} md={12} xl={5}>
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
                      <Col xs={24} md={12} xl={8}>
                        <Form.Item name="rinex" label="星历（RINEX）" rules={[{ required: true }]}>
                          <Select
                            placeholder={eph.length ? '选择星历' : '先到「星历库」上传'}
                            options={eph.map((e) => ({
                              value: e.path,
                              label: `${e.filename} (${e.rinex_version}, ${e.records_approx} 条)`,
                            }))}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={24} md={12} xl={6}>
                        <Form.Item name="start" label="开始时间（UTC）" rules={[{ required: true }]}>
                          <Input className="mono-num" placeholder="2022-01-01T00:00:00Z" />
                        </Form.Item>
                      </Col>
                    </Row>

                    <Divider style={{ margin: '8px 0 16px' }} />
                    <div className="section-label">2. 信号与射频参数</div>
                    <Row gutter={16}>
                      <Col xs={12} md={6} xl={4}>
                        <Form.Item name="duration" label="时长 s">
                          <InputNumber className="mono-num" min={1} max={600} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6} xl={4}>
                        <Form.Item name="fs" label="采样率 Hz">
                          <InputNumber
                            className="mono-num"
                            min={2000000}
                            max={61440000}
                            step={100000}
                            style={{ width: '100%' }}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6} xl={4}>
                        <Form.Item name="freq" label="中心频率 Hz">
                          <InputNumber
                            className="mono-num"
                            min={50000000}
                            max={6000000000}
                            step={1000000}
                            style={{ width: '100%' }}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6} xl={3}>
                        <Form.Item name="cn0" label="CN0 dBHz">
                          <InputNumber className="mono-num" min={20} max={60} step={1} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6} xl={3}>
                        <Form.Item name="elev_mask" label="仰角掩码 °">
                          <InputNumber className="mono-num" min={0} max={90} step={1} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6} xl={3}>
                        <Form.Item
                          name="gain"
                          label="发射增益 dB"
                          tooltip="仅记录到任务参数供参考，离线 IQ 主要受数字衰减影响"
                        >
                          <InputNumber
                            className="mono-num"
                            min={0}
                            max={89.75}
                            step={0.25}
                            style={{ width: '100%' }}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={12} md={6} xl={3}>
                        <Form.Item
                          name="atten_db"
                          label="数字衰减 dB"
                          tooltip="生成时施加的数字回退，避免近距离接收机前端饱和"
                        >
                          <InputNumber
                            className="mono-num"
                            min={0}
                            max={90}
                            step={0.5}
                            style={{ width: '100%' }}
                          />
                        </Form.Item>
                      </Col>
                    </Row>

                    <Divider style={{ margin: '8px 0 16px' }} />
                    <div className="section-label">3. 位置与轨迹</div>
                    <Row gutter={16}>
                      <Col xs={24} md={8} xl={4}>
                        <Form.Item name="lat" label="纬度">
                          <InputNumber
                            className="mono-num"
                            min={-90}
                            max={90}
                            step={0.000001}
                            style={{ width: '100%' }}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={24} md={8} xl={4}>
                        <Form.Item name="lon" label="经度">
                          <InputNumber
                            className="mono-num"
                            min={-180}
                            max={180}
                            step={0.000001}
                            style={{ width: '100%' }}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={24} md={8} xl={4}>
                        <Form.Item name="alt" label="海拔 m">
                          <InputNumber className="mono-num" step={1} style={{ width: '100%' }} />
                        </Form.Item>
                      </Col>
                      <Col xs={24} md={24} xl={12}>
                        <Form.Item name="trajectory" label="动态轨迹 CSV（可选，留空则为静态点）">
                          <Select
                            allowClear
                            placeholder="静态点；或选择「运动剖面」保存的轨迹"
                            options={trajectories.map((t) => ({
                              value: t.path,
                              label: `${t.id} · ${t.points} 点 · ${(t.distance_m / 1000).toFixed(2)} km`,
                            }))}
                          />
                        </Form.Item>
                      </Col>
                    </Row>

                    {jobActiveProfile && (
                      <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 12 }}>
                        {jobActiveProfile.modulation} · {jobActiveProfile.note}
                      </Text>
                    )}

                    <Space wrap>
                      <Button
                        type="primary"
                        icon={<PlayCircleOutlined />}
                        loading={loading}
                        onClick={submitJob}
                      >
                        生成 IQ 任务
                      </Button>
                      <Button icon={<UnorderedListOutlined />} onClick={() => setPage('jobs')}>
                        前往任务管理
                      </Button>
                    </Space>
                  </Form>
                </Card>
              </Space>
            ),
          },
        ]}
      />
    </Space>
  )
}
