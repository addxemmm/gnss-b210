import { useEffect, useState } from 'react'
import {
  Alert,
  App as AntApp,
  Button,
  Card,
  Col,
  Descriptions,
  Progress,
  Row,
  Space,
  Tag,
  Typography,
} from 'antd'
import {
  ApiOutlined,
  CheckCircleTwoTone,
  CloseCircleTwoTone,
  DashboardOutlined,
  DatabaseOutlined,
  HddOutlined,
  ReloadOutlined,
  SafetyCertificateOutlined,
  ThunderboltOutlined,
  UnorderedListOutlined,
  UsbOutlined,
  WarningOutlined,
} from '@ant-design/icons'
import PageHeader from '../components/common/PageHeader'
import StatCard from '../components/common/StatCard'
import { getHealth, type Health } from '../lib/api'
import { QUICK_STATE_META, formatTime } from '../lib/format'
import { useAppStore } from '../store/appStore'

const { Text } = Typography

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
  const { message } = AntApp.useApp()
  const setPage = useAppStore((s) => s.setPage)
  const quickStatus = useAppStore((s) => s.quickStatus)
  const refreshQuickStatus = useAppStore((s) => s.refreshQuickStatus)

  const [data, setData] = useState<Health | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)

  const load = async () => {
    setLoading(true)
    try {
      const [health] = await Promise.all([getHealth(), refreshQuickStatus()])
      setData(health)
      setError(null)
    } catch (e) {
      setError(String(e))
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    void load()
    const t = window.setInterval(() => {
      void load()
    }, 5000)
    return () => window.clearInterval(t)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const fpgaOk = data?.fpga.ok ?? false
  const deviceOk = data?.device.found ?? false
  const gpsdo = data?.clock.gpsdo ?? false
  const usbOk = data?.usb === '5000M'
  const diskFreeGb = data?.disk_free_gb
  const diskLow = typeof diskFreeGb === 'number' && diskFreeGb < 20
  const txAllowed = data?.tx_allowed ?? quickStatus?.tx_allowed ?? false
  const session = quickStatus?.session ?? null
  const sessionMeta = session
    ? (QUICK_STATE_META[session.state] ?? { text: session.state, color: 'default' })
    : QUICK_STATE_META.idle

  const serialDisplay = data?.device.serial_expected || quickStatus?.device.serial || '2548123'
  const sessionProgressPct = session
    ? session.progress <= 1
      ? Math.round(session.progress * 100)
      : Math.round(session.progress)
    : 0

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%' }}>
      <PageHeader
        icon={<DashboardOutlined />}
        title="设备健康与门禁"
        subtitle="USRP B210 硬件链路、FPGA 镜像完整性、射频发射门禁与磁盘容量巡检"
        badge={
          data ? (
            <BoolTag ok={data.ok} yes="健康检查通过" no="存在异常项" />
          ) : (
            <Tag>检测中</Tag>
          )
        }
        extra={
          <Button icon={<ReloadOutlined />} onClick={() => void load()} loading={loading}>
            刷新
          </Button>
        }
      />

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
          <StatCard
            title="FPGA 安全校验"
            value={!data ? '—' : fpgaOk ? 'MATCH' : 'MISMATCH'}
            icon={<SafetyCertificateOutlined />}
            tone={!data ? 'default' : fpgaOk ? 'success' : 'danger'}
            loading={loading && !data}
            meta={
              <Space direction="vertical" size={2} style={{ width: '100%' }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  实际:{' '}
                  {data?.fpga.md5 ? (
                    <Text
                      code
                      className="mono-num"
                      copyable={{
                        text: data.fpga.md5,
                        onCopy: () => message.success('已复制实际 FPGA MD5'),
                      }}
                    >
                      {data.fpga.md5}
                    </Text>
                  ) : (
                    '缺失'
                  )}
                </Text>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  期望:{' '}
                  {data?.fpga.expected ? (
                    <Text
                      code
                      className="mono-num"
                      copyable={{
                        text: data.fpga.expected,
                        onCopy: () => message.success('已复制期望 FPGA MD5'),
                      }}
                    >
                      {data.fpga.expected}
                    </Text>
                  ) : (
                    '—'
                  )}
                </Text>
              </Space>
            }
          />
        </Col>

        <Col xs={24} md={12} xl={6}>
          <StatCard
            title="USRP B210 设备"
            value={!data ? '—' : deviceOk ? 'FOUND' : 'MISSING'}
            icon={<UsbOutlined />}
            tone={!data ? 'default' : deviceOk ? 'success' : 'danger'}
            loading={loading && !data}
            meta={
              <Space size={6} wrap>
                <Text type="secondary">序列号</Text>
                <Text code className="mono-num" copyable={{ text: serialDisplay }}>
                  {serialDisplay}
                </Text>
              </Space>
            }
            footer={
              <Text type="secondary" className="mono-num" style={{ fontSize: 12 }}>
                uhd_find_devices rc={data?.device.uhd_find_devices_rc ?? '—'}
              </Text>
            }
          />
        </Col>

        <Col xs={24} md={12} xl={6}>
          <StatCard
            title="UHD 与 USB3 链路"
            value={data?.uhd ?? '—'}
            icon={<ApiOutlined />}
            tone={!data ? 'default' : usbOk ? 'success' : 'warning'}
            loading={loading && !data}
            meta={
              <Space size={6} wrap>
                <Text type="secondary">USB 链路</Text>
                <Tag color={usbOk ? 'success' : 'warning'} className="mono-num">
                  {data?.usb ? `USB ${data.usb}` : '—'}
                </Tag>
              </Space>
            }
            footer={
              <Text type="secondary" style={{ fontSize: 12 }}>
                {usbOk ? 'USB 3.0 5000M 全速就绪' : '建议连接 USB 3.0 (5000M) 接口'}
              </Text>
            }
          />
        </Col>

        <Col xs={24} md={12} xl={6}>
          <StatCard
            title="磁盘剩余空间"
            value={typeof diskFreeGb === 'number' ? diskFreeGb.toFixed(1) : '—'}
            suffix="GB"
            icon={<HddOutlined />}
            tone={!data ? 'default' : diskLow ? 'warning' : 'success'}
            loading={loading && !data}
            meta={
              <Text type="secondary">
                {diskLow ? '低于 20 GB 建议阈值，请及时清理' : '建议保留 > 20 GB 空间'}
              </Text>
            }
            footer={
              <Button
                type="link"
                size="small"
                style={{ padding: 0, height: 'auto' }}
                onClick={() => setPage('storage')}
              >
                前往存储与清理
              </Button>
            }
          />
        </Col>
      </Row>

      <Row gutter={[16, 16]}>
        <Col xs={24} lg={8}>
          <Card
            size="small"
            title={
              <Space size={6}>
                <UsbOutlined />
                <span>B210 测试台</span>
              </Space>
            }
            extra={<Tag color={fpgaOk ? 'success' : 'error'}>{fpgaOk ? 'FPGA OK' : 'FPGA 异常'}</Tag>}
          >
            <Space direction="vertical" size={4} style={{ width: '100%' }}>
              <Text style={{ fontSize: 12 }}>
                序列号 <Text code className="mono-num">{serialDisplay}</Text> · USB{' '}
                <span className="mono-num">{data?.usb ?? '—'}</span> ·{' '}
                {gpsdo ? 'GPSDO 10 MHz + PPS' : '无 GPSDO（短测可用）'}
              </Text>
              <Text type="secondary" style={{ fontSize: 11.5 }}>
                FPGA MD5 期望 <span className="mono-num">f8a3511c…74e</span>；备份{' '}
                <span className="mono-num">{data?.fpga.backup ?? 'fpga/usrp_b210_fpga.blackSDR.bin'}</span>
              </Text>
              <Text type="secondary" style={{ fontSize: 11.5 }}>
                红线：禁止 uhd_images_downloader / apt 升级覆盖镜像；TX 默认 dry-run，真发需屏蔽箱或 ≥40 dB 衰减。
              </Text>
              <Button size="small" type="link" style={{ padding: 0 }} onClick={() => setPage('console')}>
                打开任务台
              </Button>
            </Space>
          </Card>
        </Col>

        <Col xs={24} lg={8}>
          <Card
            size="small"
            title={
              <Space size={6}>
                <DashboardOutlined />
                <span>UB482 接收机</span>
              </Space>
            }
            extra={<Tag color="green">COM5 @ 115200</Tag>}
          >
            <Space direction="vertical" size={4} style={{ width: '100%' }}>
              <Text style={{ fontSize: 12 }}>
                主天线 <b>ANT1</b> · MASK <span className="mono-num">-0.000000</span> · TCP{' '}
                <span className="mono-num">5001/5002</span>
              </Text>
              <Text type="secondary" style={{ fontSize: 11.5 }}>
                主频 3/16 PASS：GPS 5.2 m · B1I 4.2 m · GLO G1 3.54 m（预热 55 s）；GST/G2/Multi L1 遮挡重捕已闭环。
              </Text>
              <Text type="danger" style={{ fontSize: 11.5 }}>
                禁用 freset / 随意 saveconfig / CONFIG SIGNALGROUP（不可回滚）。
              </Text>
              <Button size="small" type="link" style={{ padding: 0 }} onClick={() => setPage('jobs')}>
                查看验收任务
              </Button>
            </Space>
          </Card>
        </Col>

        <Col xs={24} lg={8}>
          <Card
            size="small"
            title={
              <Space size={6}>
                <UnorderedListOutlined />
                <span>Mi 10 手机</span>
              </Space>
            }
            extra={<Tag color="blue">e03e3272</Tag>}
          >
            <Space direction="vertical" size={4} style={{ width: '100%' }}>
              <Text style={{ fontSize: 12 }}>
                Android 13 · GNSScope 1.2.0 · 支持 GPS L1 / GAL E1 / BDS B1I / GLO G1
              </Text>
              <Text type="secondary" style={{ fontSize: 11.5 }}>
                测试前开飞行模式 + 定位；换星座必须先 adb reboot；TTFF 3×10 历史 29/30（96.7%）。
              </Text>
              <Text type="secondary" style={{ fontSize: 11.5 }}>
                旁路探针 phone_sidecar.py 用于 C/N0 与可见星核对。
              </Text>
              <Button size="small" type="link" style={{ padding: 0 }} onClick={() => setPage('settings')}>
                手机/时区设置
              </Button>
            </Space>
          </Card>
        </Col>
      </Row>

      <Row gutter={[16, 16]}>
        <Col xs={24} lg={14}>
          <Card
            title="发射门禁与当前会话"
            extra={
              <Tag color={txAllowed ? 'warning' : 'default'} className="mono-num">
                {txAllowed ? 'GNSS_ALLOW_TX=1（允许发射）' : 'dry-run（仅离线生成）'}
              </Tag>
            }
          >
            <Space direction="vertical" size={12} style={{ width: '100%' }}>
              <Alert
                type={txAllowed ? 'warning' : 'info'}
                showIcon
                message={
                  txAllowed
                    ? '射频安全提醒：已开启实时发射门禁'
                    : '当前为 dry-run 安全模式（禁止 RF 发射）'
                }
                description="仅限有线直连（Conducted）或屏蔽箱/暗室环境测试，严禁未经许可对空中辐射 GNSS 信号；直连接收机前请确保串接足够衰减器（建议 ≥ 30 dB）。"
              />

              {session ? (
                <Descriptions bordered size="small" column={{ xs: 1, sm: 2 }}>
                  <Descriptions.Item label="会话状态">
                    <Tag color={sessionMeta.color}>{sessionMeta.text}</Tag>
                  </Descriptions.Item>
                  <Descriptions.Item label="信号 / 模式">
                    <Space size={4} wrap>
                      <Tag color="blue">{session.signal ?? '—'}</Tag>
                      <Tag>{session.mode === 'route' ? '轨迹' : '静态'}</Tag>
                    </Space>
                  </Descriptions.Item>
                  <Descriptions.Item label="进度">
                    <Space size={8} style={{ width: '100%' }}>
                      <Progress
                        percent={sessionProgressPct}
                        size="small"
                        status={
                          session.state === 'failed'
                            ? 'exception'
                            : session.state === 'transmitting' || session.state === 'generating'
                              ? 'active'
                              : undefined
                        }
                        style={{ width: 120, margin: 0 }}
                      />
                      {typeof session.tx_sent_s === 'number' && (
                        <Text type="secondary" className="mono-num">
                          已发 {session.tx_sent_s.toFixed(1)}s
                        </Text>
                      )}
                    </Space>
                  </Descriptions.Item>
                  <Descriptions.Item label="更新时间">
                    <Text className="mono-num">{formatTime(session.updated_at)}</Text>
                  </Descriptions.Item>
                  <Descriptions.Item label="详情" span={2}>
                    <Text>{session.error || session.message || '—'}</Text>
                  </Descriptions.Item>
                </Descriptions>
              ) : (
                <Descriptions bordered size="small" column={2}>
                  <Descriptions.Item label="当前会话">
                    <Tag color="default">空闲（无活动发射会话）</Tag>
                  </Descriptions.Item>
                  <Descriptions.Item label="快速操作">
                    <Button
                      type="link"
                      size="small"
                      style={{ padding: 0, height: 'auto' }}
                      onClick={() => setPage('console')}
                    >
                      前往任务台发起仿真
                    </Button>
                  </Descriptions.Item>
                </Descriptions>
              )}
            </Space>
          </Card>
        </Col>

        <Col xs={24} lg={10}>
          <Card title="快捷工作流入口">
            <Space direction="vertical" size={10} style={{ width: '100%' }}>
              <Text type="secondary">
                按标准工作流完成环境检查、星历准备、基带发射与任务磁盘回收：
              </Text>
              <Row gutter={[10, 10]}>
                <Col xs={12}>
                  <Button
                    type="primary"
                    block
                    icon={<ThunderboltOutlined />}
                    onClick={() => setPage('console')}
                  >
                    任务台
                  </Button>
                </Col>
                <Col xs={12}>
                  <Button
                    block
                    icon={<ApiOutlined />}
                    onClick={() => setPage('ephemeris')}
                  >
                    星历库
                  </Button>
                </Col>
                <Col xs={12}>
                  <Button
                    block
                    icon={<UnorderedListOutlined />}
                    onClick={() => setPage('jobs')}
                  >
                    任务管理
                  </Button>
                </Col>
                <Col xs={12}>
                  <Button
                    block
                    icon={<DatabaseOutlined />}
                    onClick={() => setPage('storage')}
                  >
                    存储与清理
                  </Button>
                </Col>
              </Row>
            </Space>
          </Card>
        </Col>
      </Row>

      <Card title="详细状态">
        <Descriptions column={{ xs: 1, sm: 2 }} size="small" bordered>
          <Descriptions.Item label="整体">
            <BoolTag ok={data?.ok ?? false} yes="全部通过" no="有失败项" />
          </Descriptions.Item>
          <Descriptions.Item label="TX 允许">
            <Tag color={txAllowed ? 'warning' : 'default'} className="mono-num">
              {txAllowed ? 'GNSS_ALLOW_TX=1' : '默认 dry-run'}
            </Tag>
          </Descriptions.Item>
          <Descriptions.Item label="FPGA 校验">
            <BoolTag ok={fpgaOk} />
          </Descriptions.Item>
          <Descriptions.Item label="设备发现">
            <BoolTag ok={deviceOk} />
          </Descriptions.Item>
          <Descriptions.Item label="USB3">
            <BoolTag ok={usbOk} />
          </Descriptions.Item>
          <Descriptions.Item label="GPSDO">
            <BoolTag ok={gpsdo} yes="已锁定" no="无（内部时钟）" />
          </Descriptions.Item>
          <Descriptions.Item label="时钟源">
            <Text code className="mono-num">
              {data?.clock.source ?? '—'}
            </Text>
          </Descriptions.Item>
          <Descriptions.Item label="版本">
            <Text code className="mono-num">
              {data?.version ?? '—'}
            </Text>
          </Descriptions.Item>
        </Descriptions>
      </Card>
    </Space>
  )
}
