import { useEffect, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Form,
  InputNumber,
  Modal,
  Popconfirm,
  Progress,
  Row,
  Space,
  Statistic,
  Switch,
  Table,
  Tag,
  Typography,
  message,
} from 'antd'
import {
  ClearOutlined,
  DeleteOutlined,
  ReloadOutlined,
  SaveOutlined,
} from '@ant-design/icons'
import {
  deleteStorageJob,
  getStorageReport,
  purgeStorageIq,
  runStorageCleanup,
  saveStoragePolicy,
  type CleanupResult,
  type StorageCategory,
  type StorageJobEntry,
  type StoragePolicy,
  type StorageReport,
} from '../lib/api'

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

function fmtBytes(n: number): string {
  if (!n) return '0 B'
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB']
  let value = n
  let i = 0
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024
    i += 1
  }
  return `${value.toFixed(i === 0 ? 0 : 1)} ${units[i]}`
}

function fmtTime(value: string): string {
  const d = new Date(value)
  return Number.isNaN(d.getTime()) ? value : d.toLocaleString()
}

const kindTag: Record<string, { color: string; text: string }> = {
  job: { color: 'geekblue', text: '任务' },
  live: { color: 'purple', text: '持续' },
  stray: { color: 'default', text: '遗留' },
}

export default function Storage() {
  const [report, setReport] = useState<StorageReport | null>(null)
  const [loading, setLoading] = useState(false)
  const [working, setWorking] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [plan, setPlan] = useState<CleanupResult | null>(null)
  const [planOpen, setPlanOpen] = useState(false)
  const [form] = Form.useForm<StoragePolicy>()

  const load = async () => {
    setLoading(true)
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
    load()
    const t = setInterval(load, 15000)
    return () => clearInterval(t)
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
          ? `已清理 ${r.actions.length} 项，释放 ${fmtBytes(r.freed_bytes)}`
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
      message.success(`已释放 ${fmtBytes(r.freed_bytes)}`)
      await load()
    } catch (e) {
      message.error(String(e))
    }
  }

  const removeJob = async (row: StorageJobEntry) => {
    try {
      const r = await deleteStorageJob(row.dir)
      message.success(`已删除 ${row.dir}，释放 ${fmtBytes(r.freed_bytes)}`)
      await load()
    } catch (e) {
      message.error(String(e))
    }
  }

  const totals = report?.totals
  const disk = report?.disk
  const reclaimable = report?.plan?.freed_bytes ?? 0
  const categories = report?.categories ?? []
  const maxCategory = Math.max(1, ...categories.map((c) => c.bytes))

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <Space align="center" style={{ justifyContent: 'space-between', width: '100%' }}>
        <Text type="secondary">
          信号模拟的 IQ 文件是主要占用（int16 I/Q，4 字节/采样；90 s @ 2.5 Msps ≈ 0.9 GB）。
        </Text>
        <Space>
          <Button icon={<ReloadOutlined />} loading={loading} onClick={load}>
            刷新
          </Button>
          <Button icon={<ClearOutlined />} onClick={preview} loading={working}>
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
      </Space>

      {error && <Alert type="error" showIcon message="无法读取存储状态" description={error} />}
      {report?.warnings.map((w) => (
        <Alert key={w} type="warning" showIcon message={w} />
      ))}

      <Row gutter={[16, 16]}>
        <Col xs={24} md={12} xl={6}>
          <Card>
            <Statistic
              title="根分区剩余"
              value={disk?.free_gb ?? 0}
              suffix="GB"
              valueStyle={{
                color: (disk?.free_gb ?? 0) < (report?.policy.min_free_gb ?? 15) ? '#cf1322' : undefined,
              }}
            />
            <Text type="secondary">
              已用 {disk?.used_gb ?? 0}/{disk?.total_gb ?? 0} GB（{disk?.percent ?? 0}%）
            </Text>
            <Progress
              percent={disk?.percent ?? 0}
              status={(disk?.percent ?? 0) > 90 ? 'exception' : 'normal'}
              showInfo={false}
              size="small"
            />
          </Card>
        </Col>
        <Col xs={24} md={12} xl={6}>
          <Card>
            <Statistic title="运行记录（runs）" value={fmtBytes(totals?.jobs_bytes ?? 0)} />
            <Text type="secondary">元数据 {fmtBytes(totals?.meta_bytes ?? 0)}</Text>
          </Card>
        </Col>
        <Col xs={24} md={12} xl={6}>
          <Card>
            <Statistic title="IQ 文件" value={fmtBytes(totals?.iq_bytes ?? 0)} />
            <Text type="secondary">
              归档 {fmtBytes(totals?.archive_bytes ?? totals?.data_out_bytes ?? 0)} · 临时{' '}
              {fmtBytes(totals?.tmp_bytes ?? 0)}
            </Text>
          </Card>
        </Col>
        <Col xs={24} md={12} xl={6}>
          <Card>
            <Statistic
              title="按策略可回收"
              value={fmtBytes(reclaimable)}
              valueStyle={{ color: reclaimable > 0 ? '#3f8600' : undefined }}
            />
            <Text type="secondary">
              {report?.plan?.actions.length ?? 0} 项 · 清理后剩余 {report?.plan?.free_gb_after ?? '—'} GB
            </Text>
          </Card>
        </Col>
      </Row>

      <Card title="占用分布">
        <Space direction="vertical" style={{ width: '100%' }}>
          {categories.map((c: StorageCategory) => (
            <div key={c.key}>
              <Space style={{ justifyContent: 'space-between', width: '100%' }}>
                <Text>{c.label}</Text>
                <Text type="secondary">
                  {fmtBytes(c.bytes)} · {c.entries} 文件
                </Text>
              </Space>
              <Progress
                percent={Math.round((c.bytes / maxCategory) * 100)}
                showInfo={false}
                strokeColor={c.key === 'jobs' ? '#1668dc' : undefined}
                size="small"
              />
            </div>
          ))}
          {report && report.shm.orphans.length > 0 && (
            <Alert
              type="info"
              showIcon
              message={`/dev/shm 有 ${report.shm.orphans.length} 个残留分片，共 ${fmtBytes(
                report.shm.orphans.reduce((s, o) => s + o.bytes, 0),
              )}`}
              description="自动清理开启时会随 sweep 一起删除。"
            />
          )}
        </Space>
      </Card>

      <Card
        title="清理策略"
        extra={
          <Button type="primary" icon={<SaveOutlined />} onClick={savePolicy}>
            保存
          </Button>
        }
      >
        <Form form={form} layout="vertical" initialValues={report?.policy}>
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
          <Row gutter={16}>
            <Col xs={24} md={8} xl={4}>
              <Form.Item
                name="keep_newest"
                label="保留最新任务数"
                tooltip="即使超过总量上限也保留"
              >
                <InputNumber min={1} max={10000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={4}>
              <Form.Item name="keep_iq_newest" label="保留最新 IQ 数">
                <InputNumber min={0} max={10000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item name="purge_iq_after_hours" label="IQ 最长保留（小时）">
                <InputNumber min={0.1} max={87600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={4}>
              <Form.Item name="keep_live" label="保留 live 记录数">
                <InputNumber min={1} max={10000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item
                name="clean_shm"
                label="清理 /dev/shm 残留"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={8} xl={5}>
              <Form.Item
                name="tmp_max_age_hours"
                label="tmp 保留（小时）"
                tooltip="tmp/ 下的临时分片与编译目录超过该时间自动删除"
              >
                <InputNumber min={0} max={87600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item
                name="prune_ephemeris_days"
                label="星历保留（天）"
                tooltip="0 表示不自动清理；运行记录里已保存输入副本"
              >
                <InputNumber min={0} max={3650} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8} xl={5}>
              <Form.Item name="keep_ephemeris" label="保留最新星历数">
                <InputNumber min={0} max={10000} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
        </Form>
      </Card>

      <Card
        title="运行记录"
        extra={<Text type="secondary">共 {report?.jobs.length ?? 0} 个目录</Text>}
      >
        <Table
          rowKey="dir"
          dataSource={report?.jobs ?? []}
          loading={loading}
          pagination={{ pageSize: 8, hideOnSinglePage: true }}
          columns={[
            {
              title: '任务',
              key: 'name',
              render: (_: unknown, row: StorageJobEntry) => (
                <Space direction="vertical" size={0}>
                  <Text>{row.name}</Text>
                  <Text type="secondary" style={{ fontSize: 12 }}>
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
              render: (s: string) => (
                <Tag color={s === 'finished' ? 'success' : s === 'failed' ? 'error' : 'default'}>
                  {s}
                </Tag>
              ),
            },
            {
              title: '创建',
              dataIndex: 'created_at',
              key: 'created_at',
              render: (v: string) => <Text type="secondary">{fmtTime(v)}</Text>,
            },
            {
              title: '大小',
              dataIndex: 'size_bytes',
              key: 'size_bytes',
              sorter: (a: StorageJobEntry, b: StorageJobEntry) => a.size_bytes - b.size_bytes,
              render: (v: number) => fmtBytes(v),
            },
            {
              title: 'IQ',
              key: 'iq',
              render: (_: unknown, row: StorageJobEntry) =>
                row.has_iq ? (
                  <Text>{fmtBytes(row.iq_bytes)}</Text>
                ) : row.iq_purged ? (
                  <Tag>已清理</Tag>
                ) : (
                  <Text type="secondary">—</Text>
                ),
            },
            {
              title: '操作',
              key: 'actions',
              width: 190,
              render: (_: unknown, row: StorageJobEntry) => (
                <Space>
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
                ? `${plan.actions.length} 项，可释放 ${fmtBytes(plan.freed_bytes)}，清理后剩余 ${plan.free_gb_after} GB`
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
              { title: '对象', dataIndex: 'id', key: 'id' },
              {
                title: '大小',
                dataIndex: 'bytes',
                key: 'bytes',
                render: (v: number) => fmtBytes(v),
              },
              { title: '原因', dataIndex: 'reason', key: 'reason' },
            ]}
          />
          <Text type="secondary">
            上限参考：{fmtBytes((report?.policy.max_total_gb ?? 0) * GiB)}；当前 IQ 共{' '}
            {fmtBytes(totals?.iq_bytes ?? 0)}。
          </Text>
        </Space>
      </Modal>
    </Space>
  )
}