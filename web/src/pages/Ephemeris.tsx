import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  Button,
  Card,
  Col,
  Popconfirm,
  Row,
  Space,
  Table,
  Tag,
  Typography,
  Upload,
  message,
} from 'antd'
import {
  ApiOutlined,
  CheckCircleOutlined,
  ClockCircleOutlined,
  CloudDownloadOutlined,
  DatabaseOutlined,
  DeleteOutlined,
  InboxOutlined,
  StarOutlined,
} from '@ant-design/icons'
import type { UploadProps } from 'antd'
import PageHeader from '../components/common/PageHeader'
import StatCard from '../components/common/StatCard'
import {
  deleteEphemeris,
  fetchLatestEphemeris,
  getEphemeris,
  getQuickDefaults,
  saveQuickDefaults,
  uploadEphemeris,
  type EphemerisMeta,
  type QuickDefaultsResolved,
} from '../lib/api'
import { fmtUtc, formatBytes } from '../lib/format'

const { Text } = Typography

export default function Ephemeris() {
  const [items, setItems] = useState<EphemerisMeta[]>([])
  const [defaults, setDefaults] = useState<QuickDefaultsResolved | null>(null)
  const [loading, setLoading] = useState(false)
  const [fetching, setFetching] = useState(false)
  const [settingDefaultId, setSettingDefaultId] = useState<string | null>(null)

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const [ephList, quickDef] = await Promise.all([
        getEphemeris(),
        getQuickDefaults().catch(() => null),
      ])
      setItems(ephList)
      if (quickDef) setDefaults(quickDef)
    } catch (e) {
      message.error(String(e))
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    void load()
  }, [load])

  const defaultEphId = defaults?.ephemeris?.id ?? defaults?.defaults?.ephemeris_id ?? null

  const latestCoverage = useMemo(() => {
    const withEpoch = items.filter((item) => item.last_epoch)
    if (!withEpoch.length) return null
    withEpoch.sort((a, b) => (b.last_epoch ?? '').localeCompare(a.last_epoch ?? ''))
    return withEpoch[0]
  }, [items])

  const props: UploadProps = {
    name: 'file',
    multiple: false,
    showUploadList: false,
    customRequest: async ({ file, onSuccess, onError }) => {
      try {
        const meta = await uploadEphemeris(file as File)
        message.success(`已上传 ${meta.filename}`)
        onSuccess?.(meta)
        await load()
      } catch (e) {
        message.error(String(e))
        onError?.(e as Error)
      }
    },
  }

  const remove = async (id: string) => {
    try {
      await deleteEphemeris(id)
      message.success('已删除')
      await load()
    } catch (e) {
      message.error(String(e))
    }
  }

  const fetchLatest = async () => {
    setFetching(true)
    try {
      const meta = await fetchLatestEphemeris()
      message.success(`已获取当天星历 ${meta.filename}`)
      await load()
    } catch (e) {
      message.error(String(e))
    } finally {
      setFetching(false)
    }
  }

  const setAsDefault = async (row: EphemerisMeta) => {
    setSettingDefaultId(row.id)
    try {
      const updated = await saveQuickDefaults({ ephemeris_id: row.id })
      setDefaults(updated)
      message.success(`已将 ${row.filename} 设为默认星历`)
    } catch (e) {
      message.error(e instanceof Error ? e.message : String(e))
    } finally {
      setSettingDefaultId(null)
    }
  }

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <PageHeader
        icon={<ApiOutlined />}
        title="星历库"
        subtitle="上传或在线拉取 RINEX 2/3 广播星历（brdc*.n / *.rnx），检查星历覆盖时段并指定默认星历。"
        extra={
          <Button
            type="primary"
            icon={<CloudDownloadOutlined />}
            loading={fetching}
            onClick={fetchLatest}
          >
            获取当天星历
          </Button>
        }
      />

      <Row gutter={[16, 16]}>
        <Col xs={24} md={8}>
          <StatCard
            title="星历文件数"
            value={items.length}
            suffix="个"
            tone="primary"
            icon={<DatabaseOutlined />}
            meta="存储目录：library/ephemeris/"
            loading={loading && !items.length}
          />
        </Col>
        <Col xs={24} md={8}>
          <StatCard
            title="当前默认星历"
            value={defaults?.ephemeris?.filename ?? '未设置'}
            tone={defaults?.ephemeris ? 'success' : 'warning'}
            icon={<CheckCircleOutlined />}
            meta={
              defaults?.ephemeris ? (
                <span className="mono-num">
                  {defaults.ephemeris.rinex_version} · {defaults.ephemeris.records_approx} 条记录
                </span>
              ) : (
                '请在下方列表选择「设为默认」'
              )
            }
            loading={loading && !defaults}
          />
        </Col>
        <Col xs={24} md={8}>
          <StatCard
            title="最新覆盖时段"
            value={latestCoverage ? fmtUtc(latestCoverage.last_epoch) : '—'}
            tone="default"
            icon={<ClockCircleOutlined />}
            meta={
              latestCoverage ? (
                <span className="mono-num">
                  起始 {fmtUtc(latestCoverage.first_epoch)}（{latestCoverage.filename}）
                </span>
              ) : (
                '暂无历元时段元数据'
              )
            }
            loading={loading && !items.length}
          />
        </Col>
      </Row>

      <Card title="星历文件列表" size="small">
        <Upload.Dragger {...props} style={{ marginBottom: 16 }}>
          <p className="ant-upload-drag-icon">
            <InboxOutlined />
          </p>
          <p className="ant-upload-text">点击或拖拽 RINEX 导航文件到这里</p>
          <p className="ant-upload-hint">
            例如 brdc0010.22n 或 BRDC00IGS_R_*.rnx；文件保存在服务器{' '}
            <Text code>library/ephemeris/</Text> 目录（Storage Layout v2）。
          </p>
        </Upload.Dragger>

        <Table
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          pagination={false}
          columns={[
            {
              title: '文件',
              dataIndex: 'filename',
              key: 'filename',
              render: (filename: string, row: EphemerisMeta) => (
                <Space size={8}>
                  <Text strong className="mono-num">
                    {filename}
                  </Text>
                  {row.id === defaultEphId && <Tag color="success">当前默认</Tag>}
                </Space>
              ),
            },
            {
              title: '版本',
              dataIndex: 'rinex_version',
              key: 'rinex_version',
              width: 90,
              render: (v: string) => <Tag className="mono-num">{v}</Tag>,
            },
            {
              title: '记录',
              dataIndex: 'records_approx',
              key: 'records',
              width: 80,
              render: (v: number) => <span className="mono-num">{v}</span>,
            },
            {
              title: '大小',
              dataIndex: 'size_bytes',
              key: 'size',
              width: 95,
              render: (v: number) => <span className="mono-num">{formatBytes(v)}</span>,
            },
            {
              title: '有效期覆盖 (UTC)',
              key: 'coverage',
              render: (_: unknown, row: EphemerisMeta) =>
                row.first_epoch || row.last_epoch ? (
                  <Text className="mono-num" style={{ fontSize: 12 }}>
                    {fmtUtc(row.first_epoch)} ~ {fmtUtc(row.last_epoch)}
                  </Text>
                ) : (
                  <Text type="secondary">—</Text>
                ),
            },
            {
              title: '上传时间',
              dataIndex: 'uploaded_at',
              key: 'uploaded_at',
              render: (v: string) => (
                <Text type="secondary" className="mono-num" style={{ fontSize: 12 }}>
                  {fmtUtc(v)}
                </Text>
              ),
            },
            {
              title: '操作',
              key: 'actions',
              width: 190,
              render: (_: unknown, row: EphemerisMeta) => {
                const isDefault = row.id === defaultEphId
                return (
                  <Space size={6}>
                    <Button
                      size="small"
                      icon={<StarOutlined />}
                      disabled={isDefault}
                      loading={settingDefaultId === row.id}
                      onClick={() => setAsDefault(row)}
                    >
                      {isDefault ? '已默认' : '设为默认'}
                    </Button>
                    <Popconfirm title="删除这个星历？" onConfirm={() => remove(row.id)}>
                      <Button danger size="small" icon={<DeleteOutlined />}>
                        删除
                      </Button>
                    </Popconfirm>
                  </Space>
                )
              },
            },
          ]}
        />
      </Card>
    </Space>
  )
}
