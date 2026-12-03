import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  Alert,
  App as AntApp,
  Button,
  Card,
  Col,
  Drawer,
  Dropdown,
  Form,
  Input,
  InputNumber,
  List,
  Modal,
  Popconfirm,
  Progress,
  Row,
  Select,
  Space,
  Switch,
  Table,
  Tag,
  Tooltip,
  Typography,
} from 'antd'
import {
  CheckCircleOutlined,
  ClearOutlined,
  ControlOutlined,
  CopyOutlined,
  DatabaseOutlined,
  DeleteOutlined,
  DownloadOutlined,
  EditOutlined,
  EyeOutlined,
  FileOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  MoreOutlined,
  PauseCircleOutlined,
  PlayCircleOutlined,
  ReloadOutlined,
  SearchOutlined,
  SyncOutlined,
  UnorderedListOutlined,
} from '@ant-design/icons'
import PageHeader from '../components/common/PageHeader'
import StatCard from '../components/common/StatCard'
import {
  bulkDeleteJobs,
  deleteJob,
  editJob,
  getJobArtifact,
  getJobLogs,
  getJobs,
  renameJob,
  startJob,
  stopJob,
  getTruthSample,
  type Job,
  type TruthSample,
} from '../lib/api'
import { JOB_STATE_META, formatBytes, formatTime } from '../lib/format'

const { Text } = Typography

const STATE_OPTIONS = [
  { value: 'all', label: '全部状态' },
  { value: 'running', label: '运行中' },
  { value: 'queued', label: '排队中' },
  { value: 'finished', label: '已完成' },
  { value: 'failed', label: '失败' },
  { value: 'stopped', label: '已停止' },
]

function TruthSpark({ truth }: { truth: TruthSample | null }) {
  if (!truth || truth.points.length < 2) return null
  const lats = truth.points.map((p) => p.lat)
  const lons = truth.points.map((p) => p.lon)
  const minLat = Math.min(...lats)
  const minLon = Math.min(...lons)
  const spanLat = Math.max(Math.max(...lats) - minLat, 1e-6)
  const spanLon = Math.max(Math.max(...lons) - minLon, 1e-6)
  const points = truth.points
    .map((p) => {
      const x = 10 + ((p.lon - minLon) / spanLon) * 260
      const y = 120 - ((p.lat - minLat) / spanLat) * 100
      return `${x.toFixed(1)},${y.toFixed(1)}`
    })
    .join(' ')
  return (
    <div className="truth-spark">
      <Text type="secondary" style={{ fontSize: 12 }}>
        真值轨迹（{truth.sampled} / {truth.total_rows} 点，sha {truth.sha256_16}）
      </Text>
      <svg viewBox="0 0 280 130" width="100%" height="130" role="img" aria-label="truth trajectory">
        <polyline points={points} fill="none" stroke="#2563eb" strokeWidth="2" />
      </svg>
    </div>
  )
}

function getArtifactMeta(name: string): { label: string; color: string } {  const lower = name.toLowerCase()
  if (lower.endsWith('.iq')) return { label: 'IQ 基带', color: 'geekblue' }
  if (lower.includes('truth') || lower.endsWith('.csv')) return { label: '真值轨迹', color: 'cyan' }
  if (lower.endsWith('.log') || lower.endsWith('.txt')) return { label: '日志', color: 'default' }
  if (lower.endsWith('.json')) return { label: '元数据', color: 'purple' }
  return { label: '产物', color: 'blue' }
}

export default function Jobs() {
  const { message, modal } = AntApp.useApp()
  const [items, setItems] = useState<Job[]>([])
  const [loading, setLoading] = useState(false)
  const [logs, setLogs] = useState('')
  const [logOpen, setLogOpen] = useState(false)
  const [logAutoRefresh, setLogAutoRefresh] = useState(true)
  const [active, setActive] = useState<Job | null>(null)
  const [selected, setSelected] = useState<string[]>([])
  const [filter, setFilter] = useState('all')
  const [search, setSearch] = useState('')
  const [renameOpen, setRenameOpen] = useState(false)
  const [renameTarget, setRenameTarget] = useState<Job | null>(null)
  const [renameValue, setRenameValue] = useState('')
  const [renaming, setRenaming] = useState(false)
  const [cleaning, setCleaning] = useState(false)
  const [artifactsJob, setArtifactsJob] = useState<Job | null>(null)
  const [artifactsOpen, setArtifactsOpen] = useState(false)
  const [truthPreview, setTruthPreview] = useState<TruthSample | null>(null)
  const [preview, setPreview] = useState<{ name: string; text: string } | null>(null)
  const [previewLoading, setPreviewLoading] = useState(false)
  const [editForm] = Form.useForm()
  const [editTarget, setEditTarget] = useState<Job | null>(null)
  const [editOpen, setEditOpen] = useState(false)
  const [editSaving, setEditSaving] = useState(false)

  const load = useCallback(async (silent = false) => {
    if (!silent) setLoading(true)
    try {
      const next = await getJobs()
      setItems(next)
      setSelected((prev) => prev.filter((id) => next.some((job) => job.id === id)))
    } catch (e) {
      if (!silent) message.error(String(e))
    } finally {
      if (!silent) setLoading(false)
    }
  }, [message])

  useEffect(() => {
    void load()
    const timer = window.setInterval(() => void load(true), 3000)
    return () => window.clearInterval(timer)
  }, [load])

  useEffect(() => {
    if (!logOpen || !logAutoRefresh || !active) return
    const timer = window.setInterval(() => {
      void getJobLogs(active.id)
        .then((text) => setLogs(text))
        .catch(() => {})
    }, 3000)
    return () => window.clearInterval(timer)
  }, [logOpen, logAutoRefresh, active])

  const filtered = useMemo(() => {
    const needle = search.trim().toLowerCase()
    return items.filter((job) => {
      if (filter !== 'all' && job.state !== filter) return false
      if (!needle) return true
      return (
        job.name.toLowerCase().includes(needle) ||
        job.id.toLowerCase().includes(needle)
      )
    })
  }, [items, filter, search])

  const totalBytes = useMemo(
    () => items.reduce((sum, job) => sum + (job.disk_bytes ?? 0), 0),
    [items],
  )

  const counts = useMemo(() => {
    const result: Record<string, number> = {
      running: 0,
      queued: 0,
      finished: 0,
      failed: 0,
      stopped: 0,
    }
    for (const job of items) result[job.state] = (result[job.state] ?? 0) + 1
    return result
  }, [items])

  const openLogs = async (job: Job) => {
    setActive(job)
    setLogOpen(true)
    try {
      setLogs(await getJobLogs(job.id))
    } catch (e) {
      setLogs(String(e))
    }
  }

  const openArtifacts = (job: Job) => {
    setArtifactsJob(job)
    setArtifactsOpen(true)
    setTruthPreview(null)
    if (job.artifacts.some((name) => name.toLowerCase().includes('truth'))) {
      void getTruthSample('job', job.id, 120)
        .then((doc) => setTruthPreview(doc))
        .catch(() => setTruthPreview(null))
    }
  }

  const previewArtifact = async (job: Job, name: string) => {
    setPreviewLoading(true)
    setPreview({ name, text: '正在读取…' })
    try {
      const text = await getJobArtifact(job.id, name)
      const lines = text.split('\n')
      const shown = name.toLowerCase().endsWith('.csv')
        ? [...lines.slice(0, 20), '…', ...lines.slice(-5)].join('\n')
        : lines.slice(0, 80).join('\n')
      setPreview({ name, text: shown.trim() || '（空文件）' })
    } catch (e) {
      setPreview({ name, text: String(e) })
    } finally {
      setPreviewLoading(false)
    }
  }

  const canPreview = (name: string) =>
    /\.(json|csv|txt|log|md|ya?ml|xml)$/i.test(name)

  const refreshLogs = async () => {
    if (!active) return
    try {
      setLogs(await getJobLogs(active.id))
    } catch (e) {
      message.error(String(e))
    }
  }

  const copyLogs = async () => {
    try {
      await navigator.clipboard.writeText(logs || '')
      message.success('日志已复制到剪贴板')
    } catch {
      message.error('复制失败，请手动选择复制')
    }
  }

  const removeOne = async (job: Job) => {
    try {
      const result = await deleteJob(job.id)
      message.success(`已删除「${job.name}」，释放 ${formatBytes(result.freed_bytes)}`)
      await load()
    } catch (e) {
      message.error(String(e))
    }
  }

  const removeSelected = async () => {
    if (!selected.length) return
    setCleaning(true)
    try {
      const result = await bulkDeleteJobs({ ids: selected })
      message.success(
        `已删除 ${result.deleted} 个任务，释放 ${formatBytes(result.freed_bytes)}`,
      )
      setSelected([])
      await load()
    } catch (e) {
      message.error(String(e))
    } finally {
      setCleaning(false)
    }
  }

  const cleanupFinished = async (states: string[]) => {
    setCleaning(true)
    try {
      const result = await bulkDeleteJobs({ states })
      message.success(
        `已清理 ${result.deleted} 个任务，释放 ${formatBytes(result.freed_bytes)}`,
      )
      await load()
    } catch (e) {
      message.error(String(e))
    } finally {
      setCleaning(false)
    }
  }

  const confirmCleanup = (states: string[], label: string) => {
    modal.confirm({
      title: label,
      content: '将删除这些任务的 IQ/truth/日志文件，无法恢复。',
      okText: '清理',
      okButtonProps: { danger: true },
      cancelText: '取消',
      onOk: () => cleanupFinished(states),
    })
  }

  const startRename = (job: Job) => {
    setRenameTarget(job)
    setRenameValue(job.name)
    setRenameOpen(true)
  }

  const submitRename = async () => {
    if (!renameTarget) return
    const name = renameValue.trim()
    if (!name) {
      message.warning('任务名不能为空')
      return
    }
    setRenaming(true)
    try {
      await renameJob(renameTarget.id, name)
      message.success('已重命名')
      setRenameOpen(false)
      await load()
    } catch (e) {
      message.error(String(e))
    } finally {
      setRenaming(false)
    }
  }

  const openEdit = (job: Job) => {
    setEditTarget(job)
    const p = job.params ?? {}
    editForm.setFieldsValue({
      duration_s: p.duration_s,
      fs: p.fs,
      freq: p.freq,
      cn0: p.cn0,
      gain: p.gain ?? 85,
      atten_db: p.atten_db ?? 0,
      max_sat: p.max_sat ?? 12,
      gal_max_sat: p.gal_max_sat ?? 8,
      bds_max_sat: p.bds_max_sat ?? 10,
    })
    setEditOpen(true)
  }

  const submitEdit = async () => {
    if (!editTarget) return
    const values = await editForm.validateFields()
    setEditSaving(true)
    try {
      await editJob(editTarget.id, { params: values })
      message.success(
        editTarget.state === 'running'
          ? '参数已保存，将在下次启动生效'
          : '任务参数已更新',
      )
      setEditOpen(false)
      await load()
    } catch (e) {
      message.error(String(e))
    } finally {
      setEditSaving(false)
    }
  }

  const finishedCount = counts.finished + counts.failed + counts.stopped

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <PageHeader
        icon={<UnorderedListOutlined />}
        title="任务管理"
        subtitle="生成与离线基带任务队列、实时日志追踪、参数编辑及产物管理"
        badge={
          <Tag color="blue" className="mono-num">
            {filtered.length} / {items.length}
          </Tag>
        }
        extra={
          <Space wrap>
            <Button icon={<ReloadOutlined />} onClick={() => void load()} loading={loading}>
              刷新
            </Button>
            <Dropdown
              disabled={finishedCount === 0 || cleaning}
              trigger={['click']}
              menu={{
                items: [
                  {
                    key: 'ended',
                    label: `清理已完成/失败/停止（${finishedCount}）`,
                    icon: <ClearOutlined />,
                  },
                  { key: 'failed', label: `只清理失败/停止（${counts.failed + counts.stopped}）` },
                ],
                onClick: ({ key }) => {
                  if (key === 'ended') {
                    confirmCleanup(
                      ['finished', 'failed', 'stopped'],
                      `清理全部已结束任务（${finishedCount} 个）`,
                    )
                  } else {
                    confirmCleanup(
                      ['failed', 'stopped'],
                      `清理失败/停止任务（${counts.failed + counts.stopped} 个）`,
                    )
                  }
                },
              }}
            >
              <Button icon={<ClearOutlined />} loading={cleaning}>
                批量清理
              </Button>
            </Dropdown>
            <Popconfirm
              title={`删除选中的 ${selected.length} 个任务？`}
              description="将同时删除对应的 IQ/truth/日志文件，无法恢复。"
              okText="删除"
              okButtonProps={{ danger: true }}
              cancelText="取消"
              disabled={!selected.length}
              onConfirm={removeSelected}
            >
              <Button danger icon={<DeleteOutlined />} disabled={!selected.length}>
                删除选中
              </Button>
            </Popconfirm>
          </Space>
        }
      />

      <Alert
        type="info"
        showIcon
        message="任务管理只负责生成/停止/查看/删除 IQ 任务；射频发射请在「任务台」一键完成，避免手动误发。"
      />

      <Row gutter={[16, 16]}>
        <Col xs={12} md={6}>
          <StatCard
            title="任务总数"
            value={items.length}
            suffix="个"
            icon={<UnorderedListOutlined />}
            tone="primary"
            meta={`排队中 ${counts.queued} 个`}
          />
        </Col>
        <Col xs={12} md={6}>
          <StatCard
            title="运行中"
            value={counts.running}
            suffix="个"
            icon={<SyncOutlined spin={counts.running > 0} />}
            tone={counts.running > 0 ? 'primary' : 'default'}
            meta={counts.running > 0 ? '正在生成基带或处理' : '当前无运行任务'}
          />
        </Col>
        <Col xs={12} md={6}>
          <StatCard
            title="已完成 / 失败"
            value={`${counts.finished} / ${counts.failed + counts.stopped}`}
            icon={<CheckCircleOutlined />}
            tone={counts.failed > 0 ? 'warning' : 'success'}
            meta={`失败 ${counts.failed} · 已停止 ${counts.stopped}`}
          />
        </Col>
        <Col xs={12} md={6}>
          <StatCard
            title="磁盘占用"
            value={formatBytes(totalBytes)}
            icon={<DatabaseOutlined />}
            tone={totalBytes > 50 * 1024 ** 3 ? 'warning' : 'default'}
            meta="含 IQ、truth 与运行日志"
          />
        </Col>
      </Row>

      <Card>
        <Space style={{ marginBottom: 12 }} wrap>
          <Input
            allowClear
            prefix={<SearchOutlined />}
            placeholder="搜索任务名或 ID"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            style={{ width: 260 }}
          />
          <Select
            value={filter}
            onChange={setFilter}
            options={STATE_OPTIONS}
            style={{ width: 140 }}
          />
          <Text type="secondary" className="mono-num">
            正在运行 {counts.running} 个 · 总占用 {formatBytes(totalBytes)}
          </Text>
        </Space>

        <Table
          rowKey="id"
          dataSource={filtered}
          loading={loading}
          size="middle"
          tableLayout="fixed"
          scroll={{ x: 760 }}
          rowSelection={{
            selectedRowKeys: selected,
            onChange: (keys) => setSelected(keys as string[]),
          }}
          pagination={{ pageSize: 10, showSizeChanger: true, showTotal: (n) => `共 ${n} 个任务` }}
          columns={[
            {
              title: '任务',
              key: 'name',
              width: 240,
              render: (_: unknown, row: Job) => (
                <Space direction="vertical" size={0} style={{ maxWidth: 230 }}>
                  <Text strong ellipsis={{ tooltip: row.name }} style={{ maxWidth: 220 }}>
                    {row.name}
                  </Text>
                  <Text
                    type="secondary"
                    className="mono-num"
                    ellipsis={{ tooltip: row.id }}
                    style={{ fontSize: 11, maxWidth: 220 }}
                  >
                    {row.id}
                  </Text>
                </Space>
              ),
            },
            {
              title: '信号 / 模式',
              key: 'signal_mode',
              width: 150,
              render: (_: unknown, row: Job) => {
                const signal =
                  typeof row.params?.signal === 'string' && row.params.signal
                    ? row.params.signal
                    : '—'
                const isTrajectory = Boolean(row.params?.trajectory)
                return (
                  <Space size={4} wrap>
                    <Tag color="blue" className="mono-num">
                      {signal}
                    </Tag>
                    <Tag color={isTrajectory ? 'cyan' : 'default'}>
                      {isTrajectory ? '轨迹' : '静态'}
                    </Tag>
                  </Space>
                )
              },
            },
            {
              title: '状态',
              dataIndex: 'state',
              key: 'state',
              width: 130,
              render: (state: string, row: Job) => {
                const meta = JOB_STATE_META[state] ?? { label: state, color: 'default' }
                const tag = <Tag color={meta.color}>{meta.label}</Tag>
                const pct =
                  (row.progress ?? 0) <= 1
                    ? Math.round((row.progress ?? 0) * 100)
                    : Math.round(row.progress ?? 0)
                return (
                  <Space direction="vertical" size={4} style={{ width: '100%' }}>
                    {row.error ? <Tooltip title={row.error}>{tag}</Tooltip> : tag}
                    {row.state === 'running' && (
                      <Progress
                        percent={Math.min(100, Math.max(0, pct))}
                        size="small"
                        status="active"
                        style={{ margin: 0, width: 105 }}
                      />
                    )}
                  </Space>
                )
              },
            },
            {
              title: '创建时间',
              dataIndex: 'created_at',
              key: 'created_at',
              width: 165,
              responsive: ['xl'],
              render: (value: string) => (
                <Text type="secondary" className="mono-num">
                  {formatTime(value)}
                </Text>
              ),
            },
            {
              title: '大小',
              dataIndex: 'disk_bytes',
              key: 'disk_bytes',
              width: 90,
              responsive: ['md'],
              render: (value: number) => <span className="mono-num">{formatBytes(value)}</span>,
            },
            {
              title: '操作',
              key: 'actions',
              width: 130,
              render: (_: unknown, row: Job) => {
                const running = row.state === 'running'
                return (
                  <Space size={4}>
                    <Button
                      size="small"
                      type={running ? 'default' : 'primary'}
                      danger={running}
                      icon={running ? <PauseCircleOutlined /> : <PlayCircleOutlined />}
                      onClick={async () => {
                        try {
                          if (running) await stopJob(row.id)
                          else await startJob(row.id)
                          await load()
                        } catch (e) {
                          message.error(String(e))
                        }
                      }}
                    >
                      {running ? '停止' : '启动'}
                    </Button>
                    <Dropdown
                      trigger={['click']}
                      menu={{
                        items: [
                          { key: 'artifacts', label: '查看产物', icon: <FolderOpenOutlined /> },
                          { key: 'logs', label: '查看日志', icon: <FileTextOutlined /> },
                          { key: 'edit', label: '编辑参数', icon: <ControlOutlined /> },
                          { key: 'rename', label: '重命名', icon: <EditOutlined /> },
                          { type: 'divider' },
                          {
                            key: 'delete',
                            label: '删除任务和 IQ',
                            icon: <DeleteOutlined />,
                            danger: true,
                          },
                        ],
                        onClick: ({ key }) => {
                          if (key === 'artifacts') openArtifacts(row)
                          else if (key === 'logs') void openLogs(row)
                          else if (key === 'edit') openEdit(row)
                          else if (key === 'rename') startRename(row)
                          else if (key === 'delete') {
                            modal.confirm({
                              title: `删除「${row.name}」？`,
                              content: `将释放 ${formatBytes(row.disk_bytes)}，无法恢复。`,
                              okText: '删除',
                              okButtonProps: { danger: true },
                              cancelText: '取消',
                              onOk: () => removeOne(row),
                            })
                          }
                        },
                      }}
                    >
                      <Button size="small" icon={<MoreOutlined />} />
                    </Dropdown>
                  </Space>
                )
              },
            },
          ]}
        />
      </Card>

      <Modal
        open={logOpen}
        title={
          <Space wrap style={{ width: '100%', justifyContent: 'space-between', paddingRight: 28 }}>
            <span>{active ? `日志 · ${active.name}` : '日志'}</span>
            <Space size={8}>
              <Text type="secondary" style={{ fontSize: 12, fontWeight: 400 }}>
                自动刷新 (3s)
              </Text>
              <Switch size="small" checked={logAutoRefresh} onChange={setLogAutoRefresh} />
            </Space>
          </Space>
        }
        width={900}
        onCancel={() => setLogOpen(false)}
        footer={[
          <Button key="copy" icon={<CopyOutlined />} onClick={() => void copyLogs()}>
            复制日志
          </Button>,
          <Button key="refresh" icon={<ReloadOutlined />} onClick={() => void refreshLogs()}>
            刷新
          </Button>,
          <Button key="close" type="primary" onClick={() => setLogOpen(false)}>
            关闭
          </Button>,
        ]}
      >
        <pre className="log-terminal">{logs || '（空）'}</pre>
      </Modal>

      <Modal
        open={renameOpen}
        title="重命名任务"
        okText="保存"
        cancelText="取消"
        confirmLoading={renaming}
        onOk={submitRename}
        onCancel={() => setRenameOpen(false)}
      >
        <Input
          value={renameValue}
          onChange={(e) => setRenameValue(e.target.value)}
          placeholder="任务名"
          maxLength={120}
          onPressEnter={submitRename}
        />
      </Modal>

      <Drawer
        open={artifactsOpen}
        title={artifactsJob ? `产物 · ${artifactsJob.name}` : '产物'}
        width={660}
        placement="right"
        onClose={() => setArtifactsOpen(false)}
        extra={
          <Button size="small" onClick={() => setArtifactsOpen(false)}>
            关闭
          </Button>
        }
      >
        {artifactsJob?.artifacts.length ? (
          <>
            <TruthSpark truth={truthPreview} />
            <List
              size="small"
              bordered
            dataSource={artifactsJob.artifacts}
            renderItem={(name) => {
              const meta = getArtifactMeta(name)
              const isIq = name.toLowerCase().endsWith('.iq')
              return (
                <List.Item
                  actions={[
                    canPreview(name) ? (
                      <Button
                        key="preview"
                        type="link"
                        size="small"
                        icon={<EyeOutlined />}
                        loading={previewLoading && preview?.name === name}
                        onClick={() => void previewArtifact(artifactsJob, name)}
                      >
                        预览
                      </Button>
                    ) : null,
                    <Button
                      key="download"
                      type="link"
                      size="small"
                      icon={<DownloadOutlined />}
                      href={`/api/v1/jobs/${artifactsJob.id}/artifacts/${encodeURIComponent(name)}`}
                      target="_blank"
                      rel="noreferrer"
                    >
                      下载
                    </Button>,
                  ].filter(Boolean)}
                >
                  <List.Item.Meta
                    avatar={<FileOutlined style={{ color: '#2563eb' }} />}
                    title={
                      <Space size={8} wrap>
                        <Text code className="mono-num">
                          {name}
                        </Text>
                        <Tag color={meta.color}>{meta.label}</Tag>
                      </Space>
                    }
                    description={
                      isIq && typeof artifactsJob.disk_bytes === 'number' ? (
                        <Text type="secondary" className="mono-num" style={{ fontSize: 12 }}>
                          任务总占用 {formatBytes(artifactsJob.disk_bytes)}（主要为原始 IQ 文件）
                        </Text>
                      ) : undefined
                    }
                  />
                </List.Item>
              )
            }}
          />
          </>
        ) : (
          <Text type="secondary">该任务还没有产物（可能尚未启动）。</Text>
        )}
      </Drawer>

      <Modal
        open={Boolean(preview)}
        title={preview ? `行内预览 · ${preview.name}` : '行内预览'}
        width={820}
        onCancel={() => setPreview(null)}
        footer={
          <Space>
            <Button
              icon={<CopyOutlined />}
              onClick={() => {
                if (preview) void navigator.clipboard?.writeText(preview.text)
              }}
            >
              复制
            </Button>
            <Button type="primary" onClick={() => setPreview(null)}>
              关闭
            </Button>
          </Space>
        }
      >
        <pre className="log-terminal">{preview?.text}</pre>
      </Modal>

      <Modal
        open={editOpen}
        title={editTarget ? `编辑参数 · ${editTarget.name}` : '编辑参数'}
        width={640}
        okText="保存"
        cancelText="取消"
        confirmLoading={editSaving}
        onOk={submitEdit}
        onCancel={() => setEditOpen(false)}
      >
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 12 }}
          message={
            editTarget?.state === 'running'
              ? '任务正在运行；修改将在下次启动时生效。'
              : '修改后重新启动任务即可使用新参数。'
          }
        />
        <Form form={editForm} layout="vertical">
          <Row gutter={12}>
            <Col span={8}>
              <Form.Item name="duration_s" label="时长 s">
                <InputNumber min={1} max={600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={8}>
              <Form.Item name="fs" label="采样率 Hz">
                <InputNumber min={2000000} max={61440000} step={100000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={8}>
              <Form.Item name="freq" label="中心频率 Hz">
                <InputNumber
                  min={50000000}
                  max={6000000000}
                  step={1000000}
                  style={{ width: '100%' }}
                />
              </Form.Item>
            </Col>
            <Col span={8}>
              <Form.Item name="cn0" label="CN0 dBHz">
                <InputNumber min={20} max={60} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={8}>
              <Form.Item name="gain" label="发射增益 dB">
                <InputNumber min={0} max={89.75} step={0.25} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={8}>
              <Form.Item name="atten_db" label="数字衰减 dB">
                <InputNumber min={0} max={90} step={0.5} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={8}>
              <Form.Item name="max_sat" label="GPS 最大卫星数">
                <InputNumber min={1} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={8}>
              <Form.Item name="gal_max_sat" label="Galileo 最大卫星数">
                <InputNumber min={0} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={8}>
              <Form.Item name="bds_max_sat" label="BeiDou 最大卫星数">
                <InputNumber min={0} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
        </Form>
      </Modal>
    </Space>
  )
}
