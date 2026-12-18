import { useEffect, useMemo, useState } from 'react'
import {
  Alert,
  App as AntApp,
  Button,
  Card,
  Col,
  Divider,
  Form,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Progress,
  Row,
  Segmented,
  Space,
  Switch,
  Table,
  Tag,
  Typography,
} from 'antd'
import {
  ClearOutlined,
  DatabaseOutlined,
  DeleteOutlined,
  DownloadOutlined,
  EnvironmentOutlined,
  FileZipOutlined,
  FolderOutlined,
  HddOutlined,
  ReloadOutlined,
  SaveOutlined,
  SearchOutlined,
  SwapOutlined,
} from '@ant-design/icons'
import PageHeader from '../components/common/PageHeader'
import StatCard from '../components/common/StatCard'
import TruthSpark from '../components/common/TruthSpark'
import {
  deleteStorageJob,
  getBenchDualRx,
  getStorageReport,
  getTruthSample,
  purgeStorageIq,
  runStorageCleanup,
  saveStoragePolicy,
  type CleanupResult,
  type DualRxResponse,
  type StorageCategory,
  type StorageJobEntry,
  type StoragePolicy,
  type StorageReport,
  type TruthSample,
} from '../lib/api'
import { JOB_STATE_META, QUICK_STATE_META, formatBytes, formatTime } from '../lib/format'
import { buildDualRxCompareRows, type DualRxCompareRow } from '../lib/dualRxCompare'
import { buildDualRxKml } from '../lib/trackImport'

const { Text } = Typography

const GiB = 1024 ** 3

const ACTION_LABEL: Record<string, string> = {
  purge_iq: '清理 IQ（保留元数据）',
  delete_job: '删除任务',
  delete_live: '删除 live 记录',
  delete_shm: '清空 /dev/shm 分片',
  delete_tmp: '删除临时文件',
  delete_stray: '删除遗留目录',
}

const kindTag: Record<string, { color: string; text: string }> = {
  job: { color: 'geekblue', text: '任务' },
  live: { color: 'purple', text: '持续' },
  stray: { color: 'default', text: '遗留' },
}

function canShowTruth(row: StorageJobEntry): boolean {
  if (row.kind === 'stray') return false
  if (typeof row.has_truth === 'boolean') return row.has_truth
  return (
    Boolean(row.artifacts?.some((a) => a.toLowerCase().includes('truth'))) ||
    row.kind === 'live'
  )
}

function firstNumeric(...values: unknown[]): number | null {
  for (const value of values) {
    if (typeof value === 'number' && Number.isFinite(value)) return value
  }
  return null
}

function fmtNum(value: number | null, digits = 2): string {
  return value == null ? '—' : value.toFixed(digits)
}

/** Adapt the dual-RX truth track to the preview component's sample shape. */
function dualRxTruth(doc: DualRxResponse): TruthSample | null {
  const points = doc.tracks?.truth ?? []
  if (points.length < 2) return null
  return {
    kind: 'run',
    id: doc.run_id ?? 'dual-rx',
    points: points.map((p) => ({
      utc: null,
      lat: p.lat,
      lon: p.lon,
      alt: p.alt ?? 0,
      ve: 0,
      vn: 0,
      vu: 0,
    })),
    total_rows: points.length,
    sampled: points.length,
    sha256_16: 'dual-rx',
  }
}

const EXTRA_STATE_META: Record<string, { label: string; color: string }> = {
  ...JOB_STATE_META,
  ready: { label: QUICK_STATE_META.ready.text, color: QUICK_STATE_META.ready.color },
  done: { label: QUICK_STATE_META.done.text, color: QUICK_STATE_META.done.color },
  generating: {
    label: QUICK_STATE_META.generating.text,
    color: QUICK_STATE_META.generating.color,
  },
  starting_tx: {
    label: QUICK_STATE_META.starting_tx.text,
    color: QUICK_STATE_META.starting_tx.color,
  },
  transmitting: {
    label: QUICK_STATE_META.transmitting.text,
    color: QUICK_STATE_META.transmitting.color,
  },
  idle: { label: QUICK_STATE_META.idle.text, color: QUICK_STATE_META.idle.color },
  unknown: { label: '未知', color: 'default' },
}

export default function Storage() {
  const { message } = AntApp.useApp()
  const [report, setReport] = useState<StorageReport | null>(null)
  const [loading, setLoading] = useState(false)
  const [working, setWorking] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [plan, setPlan] = useState<CleanupResult | null>(null)
  const [planOpen, setPlanOpen] = useState(false)
  const [kindFilter, setKindFilter] = useState<string>('all')
  const [search, setSearch] = useState('')
  const [truthOpen, setTruthOpen] = useState(false)
  const [truthTarget, setTruthTarget] = useState<StorageJobEntry | null>(null)
  const [truthSample, setTruthSample] = useState<TruthSample | null>(null)
  const [truthLoading, setTruthLoading] = useState(false)
  const [truthError, setTruthError] = useState<string | null>(null)
  const [dualRx, setDualRx] = useState<DualRxResponse | null>(null)
  const [form] = Form.useForm<StoragePolicy>()

  const load = async () => {
    setLoading(true)
    void getBenchDualRx().then(setDualRx)
    try {
      const doc = await getStorageReport()
      setReport(doc)
      form.setFieldsValue(doc.policy)
      setError(null)
    } catch (e) {
      setError(String(e))
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    void load()
    const t = window.setInterval(() => {
      void load()
    }, 15000)
    return () => window.clearInterval(t)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const preview = async () => {
    setWorking(true)
    try {
      const r = await runStorageCleanup(true)
      setPlan(r)
      setPlanOpen(true)
    } catch (e) {
      message.error(String(e))
    } finally {
      setWorking(false)
    }
  }

  const applyCleanup = async () => {
    setWorking(true)
    try {
      const r = await runStorageCleanup(false)
      message.success(
        r.actions.length
          ? `已清理 ${r.actions.length} 项，释放 ${formatBytes(r.freed_bytes)}`
          : '没有需要清理的数据',
      )
      setPlanOpen(false)
      await load()
    } catch (e) {
      message.error(String(e))
    } finally {
      setWorking(false)
    }
  }

  const savePolicy = async () => {
    try {
      const values = await form.validateFields()
      await saveStoragePolicy(values)
      message.success('清理策略已保存')
      await load()
    } catch (e) {
      message.error(String(e))
    }
  }

  const purgeIq = async (row: StorageJobEntry) => {
    try {
      const r = await purgeStorageIq(row.dir)
      message.success(`已释放 ${formatBytes(r.freed_bytes)}`)
      await load()
    } catch (e) {
      message.error(String(e))
    }
  }

  const removeJob = async (row: StorageJobEntry) => {
    try {
      const r = await deleteStorageJob(row.dir)
      message.success(`已删除 ${row.dir}，释放 ${formatBytes(r.freed_bytes)}`)
      await load()
    } catch (e) {
      message.error(String(e))
    }
  }

  const openTruth = async (row: StorageJobEntry) => {
    setTruthTarget(row)
    setTruthOpen(true)
    setTruthSample(null)
    setTruthError(null)
    if (!canShowTruth(row)) {
      setTruthError('该运行目录没有 truth.csv')
      return
    }
    setTruthLoading(true)
    try {
      const doc = await getTruthSample(
        row.kind === 'live' ? 'run' : 'job',
        row.kind === 'live' ? row.dir : row.id,
        120,
      )
      setTruthSample(doc)
    } catch (e) {
      setTruthError(`无法读取真值轨迹：${String(e)}`)
    } finally {
      setTruthLoading(false)
    }
  }

  const exportDualKml = async () => {
    if (!dualRx?.available || !dualRx.tracks) {
      message.warning('尚无双机对比结果可导出')
      return
    }
    try {
      let kml: string | null = null
      try {
        const r = await fetch('/api/v1/tracks/dual-rx.kml', { cache: 'no-store' })
        if (r.ok) {
          const text = await r.text()
          if (text.includes('<kml')) kml = text
        }
      } catch {
        kml = null
      }
      if (!kml) kml = buildDualRxKml(dualRx)
      const blob = new Blob([kml], { type: 'application/vnd.google-earth.kml+xml;charset=utf-8' })
      const url = URL.createObjectURL(blob)
      const link = document.createElement('a')
      link.href = url
      link.download = 'dual_rx_tracks.kml'
      document.body.appendChild(link)
      link.click()
      link.remove()
      window.setTimeout(() => URL.revokeObjectURL(url), 1000)
      message.success('已导出 dual_rx_tracks.kml')
    } catch (e) {
      message.error(e instanceof Error ? e.message : String(e))
    }
  }

  const totals = report?.totals
  const disk = report?.disk
  const reclaimable = report?.plan?.freed_bytes ?? 0
  const categories = report?.categories ?? []
  const maxCategory = Math.max(1, ...categories.map((c) => c.bytes))
  const totalCategoryBytes = Math.max(
    1,
    categories.reduce((sum, c) => sum + c.bytes, 0),
  )

  const shmOrphans = report?.shm.orphans ?? []
  const shmOrphanBytes = shmOrphans.reduce((sum, item) => sum + item.bytes, 0)

  const filteredJobs = useMemo(() => {
    const jobs = report?.jobs ?? []
    const needle = search.trim().toLowerCase()
    return jobs.filter((row) => {
      if (kindFilter !== 'all' && row.kind !== kindFilter) return false
      if (!needle) return true
      return (
        row.name.toLowerCase().includes(needle) ||
        row.dir.toLowerCase().includes(needle) ||
        row.id.toLowerCase().includes(needle)
      )
    })
  }, [report?.jobs, kindFilter, search])

  const minFreeGb = report?.policy.min_free_gb ?? 15
  const diskCritical = typeof disk?.free_gb === 'number' && disk.free_gb < minFreeGb

  const dualTruth = dualRx ? dualRxTruth(dualRx) : null
  const dualRows = useMemo(() => (dualRx ? buildDualRxCompareRows(dualRx) : []), [dualRx])
  const dualUb = dualRx?.summary?.ub482
  const dualPhone = dualRx?.summary?.phone
  const ubP95 = firstNumeric(dualUb?.p95_horizontal_m, dualUb?.p95_m, dualUb?.p95)
  const ubCn0 = firstNumeric(dualUb?.cn0_max_dbhz, dualUb?.cn0_dbhz, dualUb?.cn0)
  const phoneCn0 = firstNumeric(dualPhone?.cn0_max_dbhz, dualPhone?.cn0_dbhz, dualPhone?.cn0)
  const phoneUsed = firstNumeric(dualPhone?.used_svs, dualPhone?.used)

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <PageHeader
        icon={<DatabaseOutlined />}
        title="存储与清理"
        subtitle="信号模拟的 IQ 文件是主要占用（int16 I/Q，4 字节/采样；90 s @ 2.5 Msps ≈ 0.9 GB）"
        extra={
          <Space wrap>
            <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
              刷新
            </Button>
            <Button icon={<ClearOutlined />} onClick={() => void preview()} loading={working}>
              预览清理
            </Button>
            <Popconfirm
              title="立即按策略清理？"
              description="将删除超出保留策略的 IQ 和旧任务，元数据/日志优先保留。"
              okText="执行清理"
              cancelText="取消"
              onConfirm={applyCleanup}
            >
              <Button type="primary" danger loading={working}>
                立即清理
              </Button>
            </Popconfirm>
          </Space>
        }
      />

      {error && <Alert type="error" showIcon message="无法读取存储状态" description={error} />}
      {report?.warnings.map((w) => (
        <Alert key={w} type="warning" showIcon message={w} />
      ))}

      <Row gutter={[16, 16]}>
        <Col xs={24} md={12} xl={6}>
          <StatCard
            title="根分区剩余"
            value={disk ? disk.free_gb.toFixed(1) : '—'}
            suffix="GB"
            icon={<HddOutlined />}
            tone={!disk ? 'default' : diskCritical ? 'danger' : 'success'}
            loading={loading && !report}
            meta={
              <span className="mono-num">
                已用 {disk?.used_gb ?? 0}/{disk?.total_gb ?? 0} GB（{disk?.percent ?? 0}%）
              </span>
            }
            footer={
              <Progress
                percent={disk?.percent ?? 0}
                status={(disk?.percent ?? 0) > 90 ? 'exception' : 'normal'}
                showInfo={false}
                size="small"
                style={{ margin: 0 }}
              />
            }
          />
        </Col>
        <Col xs={24} md={12} xl={6}>
          <StatCard
            title="运行记录（runs）"
            value={formatBytes(totals?.jobs_bytes ?? 0)}
            icon={<FolderOutlined />}
            tone="primary"
            loading={loading && !report}
            meta={<span className="mono-num">元数据 {formatBytes(totals?.meta_bytes ?? 0)}</span>}
          />
        </Col>
        <Col xs={24} md={12} xl={6}>
          <StatCard
            title="IQ 文件"
            value={formatBytes(totals?.iq_bytes ?? 0)}
            icon={<FileZipOutlined />}
            tone="default"
            loading={loading && !report}
            meta={
              <span className="mono-num">
                归档 {formatBytes(totals?.archive_bytes ?? totals?.data_out_bytes ?? 0)} · 临时{' '}
                {formatBytes(totals?.tmp_bytes ?? 0)}
              </span>
            }
          />
        </Col>
        <Col xs={24} md={12} xl={6}>
          <StatCard
            title="按策略可回收"
            value={formatBytes(reclaimable)}
            icon={<ClearOutlined />}
            tone={reclaimable > 0 ? 'success' : 'default'}
            loading={loading && !report}
            meta={
              <span className="mono-num">
                {report?.plan?.actions.length ?? 0} 项 · 清理后剩余{' '}
                {report?.plan?.free_gb_after ?? '—'} GB
              </span>
            }
          />
        </Col>
      </Row>

      {report && (
        <Alert
          type={shmOrphans.length > 0 ? 'warning' : 'success'}
          showIcon
          message={
            shmOrphans.length > 0
              ? `/dev/shm 共享内存存在 ${shmOrphans.length} 个残留分片，共 ${formatBytes(shmOrphanBytes)}`
              : '/dev/shm 共享内存状态正常（0 个残留分片）'
          }
          description={
            <span className="mono-num">
              /dev/shm 已用 {report.shm.used_gb}/{report.shm.total_gb} GB（剩余 {report.shm.free_gb}{' '}
              GB）；{report.policy.clean_shm ? '已开启随 sweep 自动清理残留分片。' : '当前未开启自动清理 /dev/shm，建议在下方策略中启用。'}
            </span>
          }
        />
      )}

      <Card title="占用分布">
        <Space direction="vertical" style={{ width: '100%' }}>
          {categories.map((c: StorageCategory) => {
            const pct = (c.bytes / totalCategoryBytes) * 100
            return (
              <div key={c.key}>
                <Space style={{ justifyContent: 'space-between', width: '100%' }}>
                  <Space size={8}>
                    <Text>{c.label}</Text>
                    <Tag className="mono-num">{pct.toFixed(1)}%</Tag>
                  </Space>
                  <Text type="secondary" className="mono-num">
                    {formatBytes(c.bytes)} · {c.entries} 文件
                  </Text>
                </Space>
                <Progress
                  percent={Math.round((c.bytes / maxCategory) * 100)}
                  showInfo={false}
                  strokeColor={c.key === 'jobs' ? '#2563eb' : undefined}
                  size="small"
                />
              </div>
            )
          })}
        </Space>
      </Card>

      <Card
        title="清理策略"
        extra={
          <Button type="primary" icon={<SaveOutlined />} onClick={() => void savePolicy()}>
            保存策略
          </Button>
        }
      >
        <Form form={form} layout="vertical" initialValues={report?.policy}>
          <div className="section-label">巡检与空间红线</div>
          <Row gutter={16}>
            <Col xs={24} md={8} xl={4}>
              <Form.Item
                name="auto_clean"
                label="自动清理"
                valuePropName="checked"
                tooltip="任务结束和后台定时都会执行一次 sweep"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item name="sweep_interval_min" label="巡检间隔（分钟）">
                <InputNumber min={1} max={1440} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item
                name="min_free_gb"
                label="保留剩余空间（GB）"
                tooltip="低于该值时触发紧急回收"
              >
                <InputNumber min={0} max={100000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item name="max_total_gb" label="runs 总量上限（GB）">
                <InputNumber min={1} max={100000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item name="max_age_days" label="任务保留天数">
                <InputNumber min={0.1} max={3650} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>

          <Divider style={{ margin: '8px 0 16px' }} />
          <div className="section-label">任务与 IQ 保留</div>
          <Row gutter={16}>
            <Col xs={24} md={8} xl={6}>
              <Form.Item
                name="keep_newest"
                label="保留最新任务数"
                tooltip="即使超过总量上限也保留"
              >
                <InputNumber min={1} max={10000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={6}>
              <Form.Item name="keep_iq_newest" label="保留最新 IQ 数">
                <InputNumber min={0} max={10000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={6}>
              <Form.Item name="purge_iq_after_hours" label="IQ 最长保留（小时）">
                <InputNumber min={0.1} max={87600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={6}>
              <Form.Item name="keep_live" label="保留 live 记录数">
                <InputNumber min={1} max={10000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>

          <Divider style={{ margin: '8px 0 16px' }} />
          <div className="section-label">临时文件与星历清理</div>
          <Row gutter={16}>
            <Col xs={24} md={8} xl={6}>
              <Form.Item
                name="clean_shm"
                label="清理 /dev/shm 残留"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={6}>
              <Form.Item
                name="tmp_max_age_hours"
                label="tmp 保留（小时）"
                tooltip="tmp/ 下的临时分片与编译目录超过该时间自动删除"
              >
                <InputNumber min={0} max={87600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={6}>
              <Form.Item
                name="prune_ephemeris_days"
                label="星历保留（天）"
                tooltip="0 表示不自动清理；运行记录里已保存输入副本"
              >
                <InputNumber min={0} max={3650} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={6}>
              <Form.Item name="keep_ephemeris" label="保留最新星历数">
                <InputNumber min={0} max={10000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
        </Form>
      </Card>

      <Card
        size="small"
        title={
          <Space size={6}>
            <SwapOutlined />
            <span>双机对比 (Dual-RX)</span>
          </Space>
        }
        extra={
          <Space size={8}>
            {dualRx?.available ? (
              <Text type="secondary" className="mono-num" style={{ fontSize: 11 }}>
                {dualRx.run_id ? `${dualRx.run_id} · ` : ''}
                {dualRx.generated_utc ? formatTime(dualRx.generated_utc) : '—'}
              </Text>
            ) : null}
            <Button
              size="small"
              icon={<DownloadOutlined />}
              disabled={!dualRx?.available || !dualRx?.tracks}
              onClick={() => void exportDualKml()}
            >
              导出 KML
            </Button>
          </Space>
        }
      >
        {dualRx === null ? (
          <Text type="secondary" style={{ fontSize: 12 }}>
            正在读取双机对比…
          </Text>
        ) : !dualRx.available || !dualRx.tracks ? (
          <Alert
            type="info"
            showIcon
            message="尚无双机对比结果"
            description={
              <span>
                运行 <span className="mono-num">python/dual_rx_report.py</span>（或{' '}
                <span className="mono-num">bench_suite.py</span>）生成{' '}
                <span className="mono-num">dual_rx_latest.json</span> 后，这里会叠绘 Truth / UB482 /
                Mi 10 三条轨迹。
              </span>
            }
          />
        ) : (
          <Space direction="vertical" size={6} style={{ width: '100%' }}>
            <Space size={4} wrap>
              <Tag color="geekblue" className="mono-num">
                UB482 P95 {fmtNum(ubP95)} m · C/N0 {fmtNum(ubCn0, 1)} dB-Hz
              </Tag>
              <Tag color="gold" className="mono-num">
                Mi 10 C/N0 {fmtNum(phoneCn0, 1)} dB-Hz · used{' '}
                {phoneUsed == null ? '—' : phoneUsed.toFixed(0)}
              </Tag>
              <Tag className="mono-num">
                underflows {dualRx.summary?.underflows ?? '—'} / stalls{' '}
                {dualRx.summary?.source_stalls ?? '—'}
              </Tag>
            </Space>
            {dualTruth ? (
              <TruthSpark
                truth={dualTruth}
                ub482Points={dualRx.tracks.ub482}
                phonePoints={dualRx.tracks.phone}
                caption={`真值轨迹（${dualTruth.points.length} 点，双机叠绘）`}
              />
            ) : (
              <Alert type="warning" showIcon message="双机结果缺少真值轨迹（truth track）" />
            )}
            <Table<DualRxCompareRow>
              className="dual-rx-compare"
              size="small"
              bordered
              pagination={false}
              rowKey="key"
              dataSource={dualRows}
              scroll={{ x: 'max-content' }}
              columns={[
                {
                  title: '接收机',
                  dataIndex: 'receiver',
                  key: 'receiver',
                  render: (v: string) => <Text strong>{v}</Text>,
                },
                {
                  title: 'Fix',
                  dataIndex: 'fix',
                  key: 'fix',
                  render: (v: string) => <span className="mono-num">{v}</span>,
                },
                {
                  title: 'Used / Visible',
                  dataIndex: 'usedVisible',
                  key: 'usedVisible',
                  render: (v: string) => <span className="mono-num">{v}</span>,
                },
                {
                  title: 'C/N0 (dB-Hz)',
                  dataIndex: 'cn0',
                  key: 'cn0',
                  render: (v: string) => <span className="mono-num">{v}</span>,
                },
                {
                  title: 'P50 / P95 (m)',
                  dataIndex: 'p50P95',
                  key: 'p50P95',
                  render: (v: string) => <span className="mono-num">{v}</span>,
                },
                {
                  title: 'Max (m)',
                  dataIndex: 'maxError',
                  key: 'maxError',
                  render: (v: string) => <span className="mono-num">{v}</span>,
                },
                {
                  title: 'AGC (dB)',
                  dataIndex: 'agc',
                  key: 'agc',
                  render: (v: string) => <span className="mono-num">{v}</span>,
                },
                {
                  title: 'TX UF / Stalls',
                  dataIndex: 'tx',
                  key: 'tx',
                  render: (v: string) => <span className="mono-num">{v}</span>,
                },
              ]}
            />
          </Space>
        )}
      </Card>

      <Card
        title="运行记录"
        extra={
          <Text type="secondary" className="mono-num">
            显示 {filteredJobs.length} / {report?.jobs.length ?? 0} 个目录
          </Text>
        }
      >
        <Space style={{ marginBottom: 12, justifyContent: 'space-between', width: '100%' }} wrap>
          <Segmented
            value={kindFilter}
            onChange={(val) => setKindFilter(String(val))}
            options={[
              { value: 'all', label: '全部' },
              { value: 'job', label: '任务' },
              { value: 'live', label: '持续' },
              { value: 'stray', label: '遗留' },
            ]}
          />
          <Input
            allowClear
            prefix={<SearchOutlined />}
            placeholder="搜索目录、任务名或 ID"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            style={{ width: 260 }}
          />
        </Space>

        <Table
          rowKey="dir"
          dataSource={filteredJobs}
          loading={loading}
          pagination={{ pageSize: 8, hideOnSinglePage: true }}
          columns={[
            {
              title: '任务',
              key: 'name',
              render: (_: unknown, row: StorageJobEntry) => (
                <Space direction="vertical" size={0}>
                  <Text strong>{row.name}</Text>
                  <Text type="secondary" className="mono-num" style={{ fontSize: 12 }}>
                    {row.dir}
                  </Text>
                </Space>
              ),
            },
            {
              title: '类型',
              key: 'kind',
              width: 90,
              render: (_: unknown, row: StorageJobEntry) => (
                <Tag color={kindTag[row.kind]?.color}>{kindTag[row.kind]?.text ?? row.kind}</Tag>
              ),
            },
            {
              title: '状态',
              dataIndex: 'state',
              key: 'state',
              width: 100,
              render: (s: string) => {
                const meta = EXTRA_STATE_META[s] ?? { label: s, color: 'default' }
                return <Tag color={meta.color}>{meta.label}</Tag>
              },
            },
            {
              title: '创建',
              dataIndex: 'created_at',
              key: 'created_at',
              render: (v: string) => (
                <Text type="secondary" className="mono-num">
                  {formatTime(v)}
                </Text>
              ),
            },
            {
              title: '大小',
              dataIndex: 'size_bytes',
              key: 'size_bytes',
              sorter: (a: StorageJobEntry, b: StorageJobEntry) => a.size_bytes - b.size_bytes,
              render: (v: number) => <span className="mono-num">{formatBytes(v)}</span>,
            },
            {
              title: 'IQ',
              key: 'iq',
              render: (_: unknown, row: StorageJobEntry) =>
                row.has_iq ? (
                  <Text className="mono-num">{formatBytes(row.iq_bytes)}</Text>
                ) : row.iq_purged ? (
                  <Tag>已清理</Tag>
                ) : (
                  <Text type="secondary">—</Text>
                ),
            },
            {
              title: '操作',
              key: 'actions',
              width: 250,
              render: (_: unknown, row: StorageJobEntry) => (
                <Space>
                  <Button
                    size="small"
                    icon={<EnvironmentOutlined />}
                    disabled={!canShowTruth(row)}
                    onClick={() => void openTruth(row)}
                  >
                    轨迹
                  </Button>
                  <Popconfirm
                    title="清理该任务的 IQ？"
                    description="保留 truth.csv / manifest / 日志，只删除大文件。"
                    okText="清理"
                    cancelText="取消"
                    disabled={!row.has_iq || row.protected}
                    onConfirm={() => purgeIq(row)}
                  >
                    <Button size="small" disabled={!row.has_iq || row.protected}>
                      清 IQ
                    </Button>
                  </Popconfirm>
                  <Popconfirm
                    title={`删除 ${row.dir}？`}
                    description="整个任务目录（含元数据）都会被删除。"
                    okText="删除"
                    cancelText="取消"
                    disabled={row.protected || row.kind !== 'job'}
                    onConfirm={() => removeJob(row)}
                  >
                    <Button
                      size="small"
                      danger
                      icon={<DeleteOutlined />}
                      disabled={row.protected || row.kind !== 'job'}
                    />
                  </Popconfirm>
                </Space>
              ),
            },
          ]}
        />
      </Card>

      <Modal
        open={planOpen}
        title={plan?.dry_run ? '清理预览（未删除）' : '清理结果'}
        width={880}
        onCancel={() => setPlanOpen(false)}
        footer={[
          <Button key="close" onClick={() => setPlanOpen(false)}>
            关闭
          </Button>,
          <Button key="apply" type="primary" danger loading={working} onClick={applyCleanup}>
            确认执行
          </Button>,
        ]}
      >
        <Space direction="vertical" style={{ width: '100%' }}>
          <Alert
            type={plan && plan.actions.length > 0 ? 'info' : 'success'}
            showIcon
            message={
              plan
                ? `${plan.actions.length} 项，可释放 ${formatBytes(plan.freed_bytes)}，清理后剩余 ${plan.free_gb_after} GB`
                : '—'
            }
          />
          <Table
            rowKey={(row) => `${row.action}:${row.path}`}
            size="small"
            dataSource={plan?.actions ?? []}
            pagination={{ pageSize: 10, hideOnSinglePage: true }}
            columns={[
              {
                title: '动作',
                dataIndex: 'action',
                key: 'action',
                render: (v: string) => ACTION_LABEL[v] ?? v,
              },
              {
                title: '对象',
                dataIndex: 'id',
                key: 'id',
                render: (v: string) => <span className="mono-num">{v}</span>,
              },
              {
                title: '大小',
                dataIndex: 'bytes',
                key: 'bytes',
                render: (v: number) => <span className="mono-num">{formatBytes(v)}</span>,
              },
              { title: '原因', dataIndex: 'reason', key: 'reason' },
            ]}
          />
          <Text type="secondary" className="mono-num">
            上限参考：{formatBytes((report?.policy.max_total_gb ?? 0) * GiB)}；当前 IQ 共{' '}
            {formatBytes(totals?.iq_bytes ?? 0)}。
          </Text>
        </Space>
      </Modal>

      <Modal
        open={truthOpen}
        title={truthTarget ? `真值轨迹 · ${truthTarget.dir}` : '真值轨迹'}
        width={640}
        onCancel={() => setTruthOpen(false)}
        footer={
          <Button onClick={() => setTruthOpen(false)}>关闭</Button>
        }
      >
        {truthLoading ? (
          <Text type="secondary">正在读取真值轨迹…</Text>
        ) : truthError ? (
          <Alert type="warning" showIcon message={truthError} />
        ) : truthSample && truthSample.points.length >= 2 ? (
          <TruthSpark truth={truthSample} />
        ) : truthSample ? (
          <Alert type="info" showIcon message="truth.csv 已存在，但可用轨迹点不足（至少需要 2 点）" />
        ) : null}
      </Modal>
    </Space>
  )
}
