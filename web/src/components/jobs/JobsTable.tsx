import {
  App as AntApp,
  Button,
  Card,
  Dropdown,
  Input,
  Progress,
  Select,
  Space,
  Table,
  Tag,
  Tooltip,
  Typography,
} from 'antd'
import {
  ControlOutlined,
  DeleteOutlined,
  EditOutlined,
  FileTextOutlined,
  FolderOpenOutlined,
  MoreOutlined,
  PauseCircleOutlined,
  PlayCircleOutlined,
  SearchOutlined,
} from '@ant-design/icons'
import { startJob, stopJob, type Job } from '../../lib/api'
import { JOB_STATE_META, formatBytes, formatTime } from '../../lib/format'

const { Text } = Typography

const STATE_OPTIONS = [
  { value: 'all', label: '全部状态' },
  { value: 'running', label: '运行中' },
  { value: 'queued', label: '排队中' },
  { value: 'finished', label: '已完成' },
  { value: 'failed', label: '失败' },
  { value: 'stopped', label: '已停止' },
]

export default function JobsTable({
  items,
  loading,
  search,
  onSearchChange,
  filter,
  onFilterChange,
  selected,
  onSelectedChange,
  runningCount,
  totalBytes,
  onChanged,
  onDelete,
  onArtifacts,
  onLogs,
  onEdit,
  onRename,
}: {
  items: Job[]
  loading: boolean
  search: string
  onSearchChange: (value: string) => void
  filter: string
  onFilterChange: (value: string) => void
  selected: string[]
  onSelectedChange: (keys: string[]) => void
  runningCount: number
  totalBytes: number
  onChanged: () => void | Promise<void>
  onDelete: (job: Job) => void | Promise<void>
  onArtifacts: (job: Job) => void
  onLogs: (job: Job) => void
  onEdit: (job: Job) => void
  onRename: (job: Job) => void
}) {
  const { message, modal } = AntApp.useApp()

  const toggleJob = async (job: Job) => {
    const running = job.state === 'running'
    try {
      if (running) await stopJob(job.id)
      else await startJob(job.id)
      await onChanged()
    } catch (e) {
      message.error(String(e))
    }
  }

  return (
    <Card>
      <Space style={{ marginBottom: 12 }} wrap>
        <Input
          allowClear
          prefix={<SearchOutlined />}
          placeholder="搜索任务名或 ID"
          value={search}
          onChange={(e) => onSearchChange(e.target.value)}
          style={{ width: 260 }}
        />
        <Select
          value={filter}
          onChange={onFilterChange}
          options={STATE_OPTIONS}
          style={{ width: 140 }}
        />
        <Text type="secondary" className="mono-num">
          正在运行 {runningCount} 个 · 总占用 {formatBytes(totalBytes)}
        </Text>
      </Space>

      <Table
        rowKey="id"
        dataSource={items}
        loading={loading}
        size="middle"
        tableLayout="fixed"
        scroll={{ x: 760 }}
        rowSelection={{
          selectedRowKeys: selected,
          onChange: (keys) => onSelectedChange(keys as string[]),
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
                    onClick={() => void toggleJob(row)}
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
                        if (key === 'artifacts') onArtifacts(row)
                        else if (key === 'logs') onLogs(row)
                        else if (key === 'edit') onEdit(row)
                        else if (key === 'rename') onRename(row)
                        else if (key === 'delete') {
                          modal.confirm({
                            title: `删除「${row.name}」？`,
                            content: `将释放 ${formatBytes(row.disk_bytes)}，无法恢复。`,
                            okText: '删除',
                            okButtonProps: { danger: true },
                            cancelText: '取消',
                            onOk: () => onDelete(row),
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
  )
}
