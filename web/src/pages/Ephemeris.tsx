import { useEffect, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Popconfirm,
  Space,
  Table,
  Tag,
  Typography,
  Upload,
  message,
} from 'antd'
import { DeleteOutlined, InboxOutlined, CloudDownloadOutlined } from '@ant-design/icons'
import type { UploadProps } from 'antd'
import {
  deleteEphemeris,
  fetchLatestEphemeris,
  getEphemeris,
  uploadEphemeris,
  type EphemerisMeta,
} from '../lib/api'

const { Text } = Typography

function bytes(n: number): string {
  if (n > 1024 * 1024) return `${(n / 1024 / 1024).toFixed(2)} MB`
  if (n > 1024) return `${(n / 1024).toFixed(1)} KB`
  return `${n} B`
}

export default function Ephemeris() {
  const [items, setItems] = useState<EphemerisMeta[]>([])
  const [loading, setLoading] = useState(false)
  const [fetching, setFetching] = useState(false)

  const load = async () => {
    setLoading(true)
    try {
      setItems(await getEphemeris())
    } catch (e) {
      message.error(String(e))
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
  }, [])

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

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <Alert
        type="info"
        showIcon
        message="上传 RINEX 2/3 导航文件（GPS brdc*.n / *.rnx），或直接点「获取当天星历」。生成任务会读取该文件。"
      />
      <Card
        title="星历文件"
        extra={
          <Button
            icon={<CloudDownloadOutlined />}
            loading={fetching}
            onClick={fetchLatest}
          >
            获取当天星历
          </Button>
        }
      >
        <Upload.Dragger {...props} style={{ marginBottom: 16 }}>
          <p className="ant-upload-drag-icon">
            <InboxOutlined />
          </p>
          <p className="ant-upload-text">点击或拖拽 RINEX 导航文件到这里</p>
          <p className="ant-upload-hint">例如 brdc0010.22n；文件保存在服务器 data/eph。</p>
        </Upload.Dragger>

        <Table
          rowKey="id"
          loading={loading}
          dataSource={items}
          pagination={false}
          columns={[
            { title: '文件', dataIndex: 'filename', key: 'filename' },
            {
              title: '版本',
              dataIndex: 'rinex_version',
              key: 'rinex_version',
              render: (v: string) => <Tag>{v}</Tag>,
            },
            { title: '记录', dataIndex: 'records_approx', key: 'records' },
            {
              title: '大小',
              dataIndex: 'size_bytes',
              key: 'size',
              render: (v: number) => bytes(v),
            },
            {
              title: '上传时间',
              dataIndex: 'uploaded_at',
              key: 'uploaded_at',
              render: (v: string) => <Text type="secondary">{v}</Text>,
            },
            {
              title: '操作',
              key: 'actions',
              render: (_: unknown, row: EphemerisMeta) => (
                <Popconfirm title="删除这个星历？" onConfirm={() => remove(row.id)}>
                  <Button danger size="small" icon={<DeleteOutlined />}>
                    删除
                  </Button>
                </Popconfirm>
              ),
            },
          ]}
        />
      </Card>
    </Space>
  )
}
