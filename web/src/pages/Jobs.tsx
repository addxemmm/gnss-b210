import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  Alert,
  App as AntApp,
  Button,
  Col,
  Dropdown,
  Popconfirm,
  Row,
  Space,
  Tag,
} from 'antd'
import {
  CheckCircleOutlined,
  ClearOutlined,
  DatabaseOutlined,
  DeleteOutlined,
  ReloadOutlined,
  SyncOutlined,
  UnorderedListOutlined,
} from '@ant-design/icons'
import PageHeader from '../components/common/PageHeader'
import StatCard from '../components/common/StatCard'
import JobArtifactsDrawer from '../components/jobs/JobArtifactsDrawer'
import JobEditModal from '../components/jobs/JobEditModal'
import JobLogModal from '../components/jobs/JobLogModal'
import JobRenameModal from '../components/jobs/JobRenameModal'
import JobsTable from '../components/jobs/JobsTable'
import { bulkDeleteJobs, deleteJob, getJobs, type Job } from '../lib/api'
import { formatBytes } from '../lib/format'

export default function Jobs() {
  const { message, modal } = AntApp.useApp()
  const [items, setItems] = useState<Job[]>([])
  const [loading, setLoading] = useState(false)
  const [selected, setSelected] = useState<string[]>([])
  const [filter, setFilter] = useState('all')
  const [search, setSearch] = useState('')
  const [cleaning, setCleaning] = useState(false)
  const [active, setActive] = useState<Job | null>(null)
  const [logOpen, setLogOpen] = useState(false)
  const [renameTarget, setRenameTarget] = useState<Job | null>(null)
  const [renameOpen, setRenameOpen] = useState(false)
  const [artifactsJob, setArtifactsJob] = useState<Job | null>(null)
  const [artifactsOpen, setArtifactsOpen] = useState(false)
  const [editTarget, setEditTarget] = useState<Job | null>(null)
  const [editOpen, setEditOpen] = useState(false)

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

  const openLogs = (job: Job) => {
    setActive(job)
    setLogOpen(true)
  }

  const openArtifacts = (job: Job) => {
    setArtifactsJob(job)
    setArtifactsOpen(true)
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
    setRenameOpen(true)
  }

  const openEdit = (job: Job) => {
    setEditTarget(job)
    setEditOpen(true)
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

      <JobsTable
        items={filtered}
        loading={loading}
        search={search}
        onSearchChange={setSearch}
        filter={filter}
        onFilterChange={setFilter}
        selected={selected}
        onSelectedChange={setSelected}
        runningCount={counts.running}
        totalBytes={totalBytes}
        onChanged={() => load()}
        onDelete={removeOne}
        onArtifacts={openArtifacts}
        onLogs={openLogs}
        onEdit={openEdit}
        onRename={startRename}
      />

      <JobLogModal open={logOpen} job={active} onClose={() => setLogOpen(false)} />
      <JobRenameModal
        open={renameOpen}
        job={renameTarget}
        onClose={() => setRenameOpen(false)}
        onRenamed={() => load()}
      />
      <JobArtifactsDrawer
        open={artifactsOpen}
        job={artifactsJob}
        onClose={() => setArtifactsOpen(false)}
      />
      <JobEditModal
        open={editOpen}
        job={editTarget}
        onClose={() => setEditOpen(false)}
        onSaved={() => load()}
      />
    </Space>
  )
}
