import { useEffect, useState } from 'react'
import { Card, Descriptions, Space, Tag, Typography } from 'antd'

const { Text } = Typography

type Settings = {
  root: string
  host: string
  port: number
  device_serial: string
  fpga_expected_md5: string
  allow_tx: boolean
  web_dist: string
}

export default function Settings() {
  const [data, setData] = useState<Settings | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    fetch('/api/v1/settings')
      .then((r) => {
        if (!r.ok) throw new Error(`HTTP ${r.status}`)
        return r.json()
      })
      .then(setData)
      .catch((e) => setError(String(e)))
  }, [])

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <Card title="运行配置">
        {error ? (
          <Text type="danger">{error}</Text>
        ) : data ? (
          <Descriptions column={1} size="small">
            <Descriptions.Item label="项目根">{data.root}</Descriptions.Item>
            <Descriptions.Item label="监听">
              {data.host}:{data.port}
            </Descriptions.Item>
            <Descriptions.Item label="设备序列号">{data.device_serial}</Descriptions.Item>
            <Descriptions.Item label="FPGA MD5">
              <Text code>{data.fpga_expected_md5}</Text>
            </Descriptions.Item>
            <Descriptions.Item label="TX">
              <Tag color={data.allow_tx ? 'warning' : 'default'}>
                {data.allow_tx ? 'GNSS_ALLOW_TX=1' : 'dry-run（默认）'}
              </Tag>
            </Descriptions.Item>
            <Descriptions.Item label="前端产物">{data.web_dist}</Descriptions.Item>
          </Descriptions>
        ) : (
          <Text type="secondary">加载中…</Text>
        )}
      </Card>
    </Space>
  )
}
