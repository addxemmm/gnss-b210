import { useEffect, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Modal,
  Popconfirm,
  Space,
  Table,
  Tag,
  Typography,
  message,
} from 'antd'
import { PauseCircleOutlined, PlayCircleOutlined, ReloadOutlined } from '@ant-design/icons'
import {
  getJobLogs,
  getJobs,
  startJob,
  stopJob,
  type Job,
} from '../lib/api'

const { Text } = Typography

const color: Record<string, string> = {
  queued: 'default',
  running: 'processing',
  finished: 'success',
  failed: 'error',
  stopped: 'warning',
}

export default function Jobs() {
  const [items, setItems] = useState<Job[]>([])
  const [loading, setLoading] = useState(false)
  const [logs, setLogs] = useState('')
  const [logOpen, setLogOpen] = useState(false)
  const [active, setActive] = useState<Job | null>(null)
  const [txOpen, setTxOpen] = useState(false)
  const [txOutput, setTxOutput] = useState('')
  const [txLoading, setTxLoading] = useState(false)

  const load = async () => {
    setLoading(true)
    try {
      setItems(await getJobs())
    } catch (e) {
      message.error(String(e))
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
    const t = setInterval(load, 2000)
    return () => clearInterval(t)
  }, [])

  const openLogs = async (job: Job) => {
    setActive(job)
    setLogOpen(true)
    try {
      setLogs(await getJobLogs(job.id))
    } catch (e) {
      setLogs(String(e))
    }
  }

  const refreshLogs = async () => {
    if (active) setLogs(await getJobLogs(active.id))
  }

  const dryRunTx = async (job: Job) => {
    setTxLoading(true)
    try {
      const r = await fetch(`/api/v1/jobs/${job.id}/tx`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ mode: 'dry_run', gain: 0, duration_s: 5 }),
      })
      const data = await r.json()
      setTxOutput(data.output ?? JSON.stringify(data, null, 2))
      setTxOpen(true)
    } catch (e) {
      setTxOutput(String(e))
      setTxOpen(true)
    } finally {
      setTxLoading(false)
    }
  }

  const realTx = async (job: Job) => {
    setTxLoading(true)
    try {
      const r = await fetch(`/api/v1/jobs/${job.id}/tx`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ mode: 'tx', gain: 0, confirm: true, duration_s: 5 }),
      })
      const data = await r.json()
      setTxOutput(data.output ?? JSON.stringify(data, null, 2))
      setTxOpen(true)
      if (!r.ok) message.error(String(data.detail ?? 'TX failed'))
      else message.success('真实发射完成（5 s）')
    } catch (e) {
      setTxOutput(String(e))
      setTxOpen(true)
    } finally {
      setTxLoading(false)
    }
  }

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <Alert
        type="warning"
        showIcon
        message="Demo 阶段只生成 IQ/truth；发射由独立的 gnss-tx 完成，默认 dry-run。"
      />
      <Card
        title="任务"
        extra={
          <Button icon={<ReloadOutlined />} onClick={load} loading={loading}>
            刷新
          </Button>
        }
      >
        <Table
          rowKey="id"
          dataSource={items}
          pagination={false}
          columns={[
            { title: '任务', dataIndex: 'name', key: 'name' },
            { title: 'ID', dataIndex: 'id', key: 'id' },
            {
              title: '状态',
              dataIndex: 'state',
              key: 'state',
              render: (s: string) => <Tag color={color[s] ?? 'default'}>{s}</Tag>,
            },
            {
              title: '创建',
              dataIndex: 'created_at',
              key: 'created_at',
              render: (v: string) => <Text type="secondary">{v}</Text>,
            },
            {
              title: '产物',
              dataIndex: 'artifacts',
              key: 'artifacts',
              render: (a: string[], row: Job) => (
                <Space wrap>
                  {a.map((n) => (
                    <a key={n} href={`/api/v1/jobs/${row.id}/artifacts/${n}`} target="_blank" rel="noreferrer">
                      {n}
                    </a>
                  ))}
                </Space>
              ),
            },
            {
              title: '操作',
              key: 'actions',
              render: (_: unknown, row: Job) => (
                <Space>
                  <Button
                    size="small"
                    type="primary"
                    icon={<PlayCircleOutlined />}
                    disabled={row.state === 'running'}
                    onClick={async () => {
                      await startJob(row.id)
                      await load()
                    }}
                  >
                    启动
                  </Button>
                  <Button
                    size="small"
                    danger
                    icon={<PauseCircleOutlined />}
                    disabled={row.state !== 'running'}
                    onClick={async () => {
                      await stopJob(row.id)
                      await load()
                    }}
                  >
                    停止
                  </Button>
                  <Button size="small" onClick={() => openLogs(row)}>
                    日志
                  </Button>
                  <Button size="small" loading={txLoading} onClick={() => dryRunTx(row)}>
                    发射 dry-run
                  </Button>
                  <Popconfirm
                    title="真实发射 5 秒？"
                    description="确认 TX 已接衰减/假负载/屏蔽箱，不是天线空口。"
                    okText="确认发射"
                    cancelText="取消"
                    onConfirm={() => realTx(row)}
                  >
                    <Button size="small" danger>
                      真实发射
                    </Button>
                  </Popconfirm>
                </Space>
              ),
            },
          ]}
        />
      </Card>

      <Modal
        open={logOpen}
        title={active ? `日志 ${active.id}` : '日志'}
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
        open={txOpen}
        title="gnss-tx dry-run 输出"
        width={900}
        onCancel={() => setTxOpen(false)}
        footer={[
          <Button key="close" type="primary" onClick={() => setTxOpen(false)}>
            关闭
          </Button>,
        ]}
      >
        <pre style={{ maxHeight: 520, overflow: 'auto', fontSize: 12 }}>{txOutput || '（空）'}</pre>
      </Modal>
    </Space>
  )
}
