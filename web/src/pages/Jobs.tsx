import { useEffect, useMemo, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Divider,
  Dropdown,
  Form,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Row,
  Select,
  Space,
  Statistic,
  Table,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd'
import {
  ClearOutlined,
  ControlOutlined,
  DeleteOutlined,
  EditOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  MoreOutlined,
  PauseCircleOutlined,
  PlayCircleOutlined,
  ReloadOutlined,
  SearchOutlined,
} from '@ant-design/icons'
import {
  bulkDeleteJobs,
  deleteJob,
  editJob,
  getJobLogs,
  getJobs,
  renameJob,
  startJob,
  stopJob,
  type Job,
} from '../lib/api'

const { Text } = Typography

const STATE_META: Record<string, { label: string; color: string }> = {
  queued: { label: '排队中', color: 'default' },
  running: { label: '运行中', color: 'processing' },
  finished: { label: '已完成', color: 'success' },
  failed: { label: '失败', color: 'error' },
  stopped: { label: '已停止', color: 'warning' },
}

const STATE_OPTIONS = [
  { value: 'all', label: '全部状态' },
  { value: 'running', label: '运行中' },
  { value: 'queued', label: '排队中' },
  { value: 'finished', label: '已完成' },
  { value: 'failed', label: '失败' },
  { value: 'stopped', label: '已停止' },
]

function formatBytes(n?: number): string {
  if (!n || n <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let value = n
  let index = 0
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024
    index += 1
  }
  const digits = index === 0 || value >= 100 ? 0 : 1
  return `${value.toFixed(digits)} ${units[index]}`
}

function formatTime(value?: string | null): string {
  if (!value) return '-'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return value
  return date.toLocaleString('zh-CN', { hour12: false })
}

export default function Jobs() {
  const [items, setItems] = useState<Job[]>([])
  const [loading, setLoading] = useState(false)
  const [logs, setLogs] = useState('')
  const [logOpen, setLogOpen] = useState(false)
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
  const [editForm] = Form.useForm()
  const [editTarget, setEditTarget] = useState<Job | null>(null)
  const [editOpen, setEditOpen] = useState(false)
  const [editSaving, setEditSaving] = useState(false)

  const load = async (silent = false) => {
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
  }

  useEffect(() => {
    load()
    const timer = setInterval(() => load(true), 3000)
    return () => clearInterval(timer)
  }, [])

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
  }

  const refreshLogs = async () => {
    if (active) setLogs(await getJobLogs(active.id))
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
    Modal.confirm({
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
      <Alert
        type="info"
        showIcon
        message="任务管理只负责生成/停止/查看/删除 IQ 任务；发射在「任务台」一键完成，避免手动误发。"
      />

      <Row gutter={[16, 16]}>
        <Col xs={12} md={6}>
          <Card size="small" className="jobs-stat-card">
            <Statistic title="任务总数" value={items.length} suffix="个" />
          </Card>
        </Col>
        <Col xs={12} md={6}>
          <Card size="small" className="jobs-stat-card">
            <Statistic
              title="运行中"
              value={counts.running}
              valueStyle={{ color: '#1677ff' }}
              suffix="个"
            />
          </Card>
        </Col>
        <Col xs={12} md={6}>
          <Card size="small" className="jobs-stat-card">
            <Statistic
              title="已完成 / 失败"
              value={`${counts.finished} / ${counts.failed + counts.stopped}`}
            />
          </Card>
        </Col>
        <Col xs={12} md={6}>
          <Card size="small" className="jobs-stat-card">
            <Statistic
              title="磁盘占用"
              value={formatBytes(totalBytes)}
              valueStyle={{ color: totalBytes > 50 * 1024 ** 3 ? '#fa541c' : undefined }}
            />
          </Card>
        </Col>
      </Row>

      <Card
        title={
          <Space size={8}>
            <span>任务列表</span>
            <Tag color="blue">
              {filtered.length} / {items.length}
            </Tag>
          </Space>
        }
        extra={
          <Space wrap>
            <Button icon={<ReloadOutlined />} onClick={() => load()} loading={loading}>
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
      >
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
          <Text type="secondary">
            正在运行 {counts.running} 个 · 总占用 {formatBytes(totalBytes)}
          </Text>
        </Space>

        <Table
          rowKey="id"
          dataSource={filtered}
          loading={loading}
          size="middle"
          tableLayout="fixed"
          scroll={{ x: 600 }}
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
                <Space direction="vertical" size={0} style={{ maxWidth: 240 }}>
                  <Text strong ellipsis={{ tooltip: row.name }} style={{ maxWidth: 230 }}>
                    {row.name}
                  </Text>
                  <Text
                    type="secondary"
                    ellipsis={{ tooltip: row.id }}
                    style={{ fontSize: 11, maxWidth: 230 }}
                  >
                    {row.id}
                  </Text>
                </Space>
              ),
            },
            {
              title: '状态',
              dataIndex: 'state',
              key: 'state',
              width: 90,
              render: (state: string, row: Job) => {
                const meta = STATE_META[state] ?? { label: state, color: 'default' }
                const tag = <Tag color={meta.color}>{meta.label}</Tag>
                return row.error ? <Tooltip title={row.error}>{tag}</Tooltip> : tag
              },
            },
            {
              title: '创建时间',
              dataIndex: 'created_at',
              key: 'created_at',
              width: 160,
              responsive: ['xl'],
              render: (value: string) => <Text type="secondary">{formatTime(value)}</Text>,
            },
            {
              title: '大小',
              dataIndex: 'disk_bytes',
              key: 'disk_bytes',
              width: 80,
              responsive: ['md'],
              render: (value: number) => formatBytes(value),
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
                        if (running) await stopJob(row.id)
                        else await startJob(row.id)
                        await load()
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
                          else if (key === 'logs') openLogs(row)
                          else if (key === 'edit') openEdit(row)
                          else if (key === 'rename') startRename(row)
                          else if (key === 'delete') {
                            Modal.confirm({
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
        title={active ? `日志 · ${active.name}` : '日志'}
        width={900}
        onCancel={() => setLogOpen(false)}
        footer={[
          <Button key="refresh" onClick={refreshLogs}>
            刷新
          </Button>,
          <Button key="close" type="primary" onClick={() => setLogOpen(false)}>
            关闭
          </Button>,
        ]}
      >
        <pre style={{ maxHeight: 480, overflow: 'auto', fontSize: 12 }}>{logs || '（空）'}</pre>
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

      <Modal
        open={artifactsOpen}
        title={artifactsJob ? `产物 · ${artifactsJob.name}` : '产物'}
        width={560}
        onCancel={() => setArtifactsOpen(false)}
        footer={
          <Button type="primary" onClick={() => setArtifactsOpen(false)}>
            关闭
          </Button>
        }
      >
        <Space direction="vertical" size={8}>
          {(artifactsJob?.artifacts ?? []).map((name) => (
            <span key={name}>
              <a
                href={`/api/v1/jobs/${artifactsJob?.id}/artifacts/${name}`}
                target="_blank"
                rel="noreferrer"
              >
                {name}
              </a>
              {name === 'rf.iq' && (
                <Text type="secondary" style={{ marginLeft: 8, fontSize: 11 }}>
                  原始 IQ，占用 {formatBytes(artifactsJob?.disk_bytes)}
                </Text>
              )}
            </span>
          ))}
          {!artifactsJob?.artifacts.length && (
            <Text type="secondary">该任务还没有产物（可能尚未启动）。</Text>
          )}
        </Space>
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
