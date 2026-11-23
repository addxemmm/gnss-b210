import { useEffect, useState } from 'react'
import {
  Alert,
  Button,
  Card,
  Col,
  Descriptions,
  Row,
  Space,
  Statistic,
  Tag,
  Typography,
} from 'antd'
import {
  CheckCircleTwoTone,
  CloseCircleTwoTone,
  ReloadOutlined,
  WarningOutlined,
} from '@ant-design/icons'
import { getHealth, type Health } from '../lib/api'

const { Text, Title } = Typography

function BoolTag({ ok, yes = 'OK', no = 'FAIL' }: { ok: boolean; yes?: string; no?: string }) {
  return ok ? (
    <Tag icon={<CheckCircleTwoTone twoToneColor="#52c41a" />} color="success">
      {yes}
    </Tag>
  ) : (
    <Tag icon={<CloseCircleTwoTone twoToneColor="#ff4d4f" />} color="error">
      {no}
    </Tag>
  )
}

export default function Dashboard() {
  const [data, setData] = useState<Health | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  const load = async () => {
    setLoading(true)
    try {
      setData(await getHealth())
      setError(null)
    } catch (e) {
      setError(String(e))
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
    const t = setInterval(load, 5000)
    return () => clearInterval(t)
  }, [])

  const fpgaOk = data?.fpga.ok ?? false
  const deviceOk = data?.device.found ?? false
  const gpsdo = data?.clock.gpsdo ?? false

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <Space align="center" style={{ justifyContent: 'space-between', width: '100%' }}>
        <Title level={4} style={{ margin: 0 }}>
          设备健康
        </Title>
        <Button icon={<ReloadOutlined />} onClick={load} loading={loading}>
          刷新
        </Button>
      </Space>

      {error && <Alert type="error" showIcon message="后端不可达" description={error} />}

      {data && !fpgaOk && (
        <Alert
          type="error"
          showIcon
          message="FPGA 校验失败，禁止发射"
          description={`期望 ${data.fpga.expected}，实际 ${data.fpga.md5 ?? '缺失'}。请恢复 blackSDR 镜像后再操作。`}
        />
      )}

      {data && !gpsdo && (
        <Alert
          type="warning"
          showIcon
          icon={<WarningOutlined />}
          message="未检测到 GPSDO（非必须）"
          description="短时功能验证/定位可忽略；定量时间/速度、长时间运行、双设备同步、载波相位/RTK 需要外部 10 MHz + PPS。"
        />
      )}

      <Row gutter={[16, 16]}>
        <Col xs={24} md={12} xl={6}>
          <Card>
            <Statistic
              title="FPGA"
              value={fpgaOk ? 'MATCH' : 'MISMATCH'}
              valueStyle={{ color: fpgaOk ? '#3f8600' : '#cf1322' }}
            />
            <Text type="secondary" ellipsis style={{ fontSize: 12 }}>
              {data?.fpga.md5 ?? '—'}
            </Text>
          </Card>
        </Col>
        <Col xs={24} md={12} xl={6}>
          <Card>
            <Statistic title="设备" value={deviceOk ? 'FOUND' : 'MISSING'} />
            <Text type="secondary">serial {data?.device.serial_expected ?? '—'}</Text>
          </Card>
        </Col>
        <Col xs={24} md={12} xl={6}>
          <Card>
            <Statistic title="UHD" value={data?.uhd ?? '—'} />
            <Text type="secondary">USB {data?.usb ?? '—'}</Text>
          </Card>
        </Col>
        <Col xs={24} md={12} xl={6}>
          <Card>
            <Statistic title="磁盘剩余" value={data?.disk_free_gb ?? 0} suffix="GB" />
            <Text type="secondary">建议保留 &gt;20 GB</Text>
          </Card>
        </Col>
      </Row>

      <Card title="详细状态">
        <Descriptions column={2} size="small">
          <Descriptions.Item label="整体">
            <BoolTag ok={data?.ok ?? false} yes="全部通过" no="有失败项" />
          </Descriptions.Item>
          <Descriptions.Item label="TX 允许">
            <Tag color={data?.tx_allowed ? 'warning' : 'default'}>
              {data?.tx_allowed ? 'GNSS_ALLOW_TX=1' : '默认 dry-run'}
            </Tag>
          </Descriptions.Item>
          <Descriptions.Item label="FPGA 校验">
            <BoolTag ok={fpgaOk} />
          </Descriptions.Item>
          <Descriptions.Item label="设备发现">
            <BoolTag ok={deviceOk} />
          </Descriptions.Item>
          <Descriptions.Item label="USB3">
            <BoolTag ok={data?.usb === '5000M'} />
          </Descriptions.Item>
          <Descriptions.Item label="GPSDO">
            <BoolTag ok={gpsdo} yes="已锁定" no="无（内部时钟）" />
          </Descriptions.Item>
          <Descriptions.Item label="时钟源">{data?.clock.source ?? '—'}</Descriptions.Item>
          <Descriptions.Item label="版本">{data?.version ?? '—'}</Descriptions.Item>
        </Descriptions>
      </Card>

      <Card title="快速操作（占位）">
        <Space wrap>
          <Button type="primary" disabled>
            新建场景
          </Button>
          <Button disabled>生成 IQ</Button>
          <Button danger disabled>
            发射
          </Button>
          <Button disabled>停止</Button>
        </Space>
        <div style={{ marginTop: 12 }}>
          <Text type="secondary">
            发射按钮在 Stage C/G 接入；当前只做健康检查与安全门禁。
          </Text>
        </div>
      </Card>
    </Space>
  )
}
