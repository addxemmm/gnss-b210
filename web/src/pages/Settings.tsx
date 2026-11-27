import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  Alert,
  App as AntApp,
  Button,
  Card,
  Col,
  Descriptions,
  Divider,
  Form,
  Input,
  InputNumber,
  Row,
  Select,
  Space,
  Switch,
  Tag,
  Typography,
} from 'antd'
import {
  ApiOutlined,
  CloudDownloadOutlined,
  ExperimentOutlined,
  GlobalOutlined,
  ReloadOutlined,
  SaveOutlined,
  SettingOutlined,
} from '@ant-design/icons'
import PageHeader from '../components/common/PageHeader'
import {
  fetchLatestEphemeris,
  getAppSettings,
  getQuickDefaults,
  saveQuickDefaults,
  saveUiSettings,
  type AppSettings,
  type QuickDefaults,
  type QuickDefaultsResolved,
} from '../lib/api'
import { formatTime } from '../lib/format'
import { useAppStore } from '../store/appStore'

const { Text } = Typography

const TIMEZONE_OPTIONS = Array.from({ length: 57 }, (_, i) => {
  const offset = (i - 24) * 30 // -720 .. +840 in 30-min steps
  const sign = offset >= 0 ? '+' : '-'
  const abs = Math.abs(offset)
  const h = Math.floor(abs / 60)
  const m = abs % 60
  const clock = m ? `${h}:${String(m).padStart(2, '0')}` : String(h)
  const name =
    offset === 480
      ? '北京时间'
      : offset === 0
        ? 'UTC'
        : offset === 540
          ? '东京'
          : offset === -300
            ? '纽约'
            : ''
  return {
    value: offset,
    label: `UTC${sign}${clock}${name ? ` · ${name}` : ''}`,
  }
})

export default function Settings() {
  const { message } = AntApp.useApp()
  const setPage = useAppStore((s) => s.setPage)
  const refreshQuickStatus = useAppStore((s) => s.refreshQuickStatus)

  const [data, setData] = useState<AppSettings | null>(null)
  const [defaults, setDefaults] = useState<QuickDefaultsResolved | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [fetching, setFetching] = useState(false)
  const [uiForm] = Form.useForm()
  const [defaultsForm] = Form.useForm<QuickDefaults>()

  const load = useCallback(async () => {
    try {
      const [s, d] = await Promise.all([getAppSettings(), getQuickDefaults()])
      setData(s)
      setDefaults(d)
      uiForm.setFieldsValue(s.ui)
      defaultsForm.setFieldsValue(d.defaults)
      setError(null)
    } catch (e) {
      setError(String(e))
    }
  }, [uiForm, defaultsForm])

  useEffect(() => {
    void load()
  }, [load])

  const ephOptions = useMemo(
    () =>
      (defaults?.available_ephemeris ?? []).map((e) => ({
        value: e.id,
        label: `${e.filename}（${e.last_epoch?.slice(0, 16).replace('T', ' ') ?? '—'}）`,
      })),
    [defaults?.available_ephemeris],
  )

  const saveUi = async () => {
    setSaving(true)
    try {
      const values = await uiForm.validateFields()
      const ui = await saveUiSettings(values)
      message.success(`显示设置已保存：UTC${ui.timezone_offset_min >= 0 ? '+' : ''}${ui.timezone_offset_min / 60} 时区`)
      await Promise.all([load(), refreshQuickStatus()])
    } catch (e) {
      message.error(String(e))
    } finally {
      setSaving(false)
    }
  }

  const saveDefaults = async () => {
    setSaving(true)
    try {
      const values = await defaultsForm.validateFields()
      await saveQuickDefaults(values)
      message.success('全局默认仿真参数已保存')
      await Promise.all([load(), refreshQuickStatus()])
    } catch (e) {
      message.error(String(e))
    } finally {
      setSaving(false)
    }
  }

  const fetchLatest = async () => {
    setFetching(true)
    try {
      const eph = await fetchLatestEphemeris()
      await saveQuickDefaults({ ephemeris_id: eph.id })
      message.success(`已获取最新星历：${eph.id}`)
      await Promise.all([load(), refreshQuickStatus()])
    } catch (e) {
      message.error(String(e))
    } finally {
      setFetching(false)
    }
  }

  return (
    <Space direction="vertical" size="middle" style={{ width: '100%', maxWidth: 980 }}>
      <PageHeader
        icon={<SettingOutlined />}
        title="系统设置"
        subtitle="全局显示偏好、兜底仿真默认参数与服务端环境信息；单信号专属默认值请在「信号与离线生成 -> 信号库」中精细调整"
        extra={
          <Button icon={<ReloadOutlined />} onClick={() => void load()}>
            刷新
          </Button>
        }
      />

      <Card
        title={
          <Space>
            <GlobalOutlined style={{ color: '#2563eb' }} />
            <span>显示与时间</span>
          </Space>
        }
        extra={<Tag color="geekblue">默认 UTC+8</Tag>}
      >
        <Text type="secondary">
          界面显示和自定义时间输入都使用这里的时区；写入导航电文的始终是 UTC
          对应的 GPS / Galileo / BDT 时间。
        </Text>
        <Form form={uiForm} layout="vertical" style={{ marginTop: 12 }}>
          <Row gutter={16}>
            <Col xs={24} md={10}>
              <Form.Item name="timezone_offset_min" label="显示时区">
                <Select options={TIMEZONE_OPTIONS} showSearch optionFilterProp="label" />
              </Form.Item>
            </Col>
            <Col xs={24} md={7}>
              <Form.Item name="auto_retime" label="超出星历自动外推" valuePropName="checked">
                <Switch />
              </Form.Item>
              <Text type="secondary" style={{ fontSize: 12 }}>
                允许任意过去/未来时间；会移动星历参考时刻。
              </Text>
            </Col>
            <Col xs={24} md={7}>
              <Form.Item
                name="auto_signal_profile"
                label="切换系统自动套参数"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
              <Text type="secondary" style={{ fontSize: 12 }}>
                任务台选择 GPS/Galileo/B1I 时自动填采样率、增益等。
              </Text>
            </Col>
          </Row>
          <Button type="primary" icon={<SaveOutlined />} loading={saving} onClick={() => void saveUi()}>
            保存显示设置
          </Button>
        </Form>
      </Card>

      <Card
        title={
          <Space>
            <SettingOutlined style={{ color: '#2563eb' }} />
            <span>全局默认仿真参数</span>
          </Space>
        }
        extra={
          <Space wrap>
            <Button
              size="small"
              icon={<ExperimentOutlined />}
              onClick={() => setPage('gnss')}
            >
              前往信号库
            </Button>
            <Button
              size="small"
              icon={<ApiOutlined />}
              onClick={() => setPage('ephemeris')}
            >
              前往星历库
            </Button>
            <Button
              size="small"
              icon={<CloudDownloadOutlined />}
              loading={fetching}
              onClick={() => void fetchLatest()}
            >
              获取最新星历
            </Button>
          </Space>
        }
      >
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 14 }}
          message="全局默认 vs 单信号专属参数"
          description={
            <Space direction="vertical" size={6}>
              <Text>
                此处设置的是全局兜底默认参数；各个信号的专属默认采样率、CN0、发射增益、数字衰减与卫星上限等，可在{' '}
                <Text strong>信号与离线生成 → 信号库</Text> 中按信号独立保存（开启「切换系统自动套参数」后任务台会优先套用对应信号档案）。
              </Text>
              <Space size={8} wrap>
                <Button size="small" type="link" style={{ padding: 0 }} onClick={() => setPage('gnss')}>
                  打开信号与离线生成 → 信号库
                </Button>
                <Button size="small" type="link" style={{ padding: 0 }} onClick={() => setPage('ephemeris')}>
                  打开星历库管理
                </Button>
              </Space>
            </Space>
          }
        />

        <Form form={defaultsForm} layout="vertical">
          <Form.Item name="ephemeris_id" label="默认星历文件">
            <Select allowClear options={ephOptions} placeholder="默认使用最新星历" />
          </Form.Item>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name="duration_s" label="默认时长 s">
                <InputNumber min={5} max={600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name="fs" label="采样率 Msps">
                <Select
                  options={[
                    { value: 2_046_000, label: '2.046（L1C/L2C/B1C）' },
                    { value: 2_500_000, label: '2.5' },
                    { value: 4_092_000, label: '4.092（B1I / B2I）' },
                    { value: 5_000_000, label: '5' },
                    { value: 10_000_000, label: '10（GLONASS G1 / G2）' },
                    { value: 20_460_000, label: '20.46（L5 / B1C / B2a / B2b / B3I / E5a/E5b）' },
                  ]}
                />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name="cn0" label="C/N0 dB-Hz">
                <InputNumber min={20} max={60} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name="gain" label="增益 dB">
                <InputNumber min={0} max={89.75} step={0.25} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name="atten_db" label="数字衰减 dB">
                <InputNumber min={0} max={90} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name="max_sat" label="GPS/Galileo 卫星数">
                <InputNumber min={4} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name="bds_max_sat" label="BeiDou 卫星数">
                <InputNumber min={4} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name="route_hold_s" label="路线起始保持 s">
                <InputNumber min={0} max={300} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item name="start_mode" label="默认仿真时间">
                <Select
                  options={[
                    { value: 'now', label: '当前时间' },
                    { value: 'ephemeris', label: '星历中点' },
                    { value: 'custom', label: '自定义 UTC' },
                  ]}
                />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name="loop" label="默认持续发射" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name="tx_after_generate" label="生成后立即发射" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Form.Item noStyle shouldUpdate={(a, b) => a.start_mode !== b.start_mode}>
            {({ getFieldValue }) =>
              getFieldValue('start_mode') === 'custom' ? (
                <Form.Item name="start" label="自定义起始时间（UTC ISO）">
                  <Input placeholder="2026-11-24T05:30:00Z" />
                </Form.Item>
              ) : null
            }
          </Form.Item>
          <Button type="primary" icon={<SaveOutlined />} loading={saving} onClick={() => void saveDefaults()}>
            保存默认参数
          </Button>
        </Form>
      </Card>

      <Card title="星历与服务端信息">
        {error ? (
          <Text type="danger">{error}</Text>
        ) : defaults?.ephemeris ? (
          <>
            <Descriptions column={1} size="small" bordered>
              <Descriptions.Item label="当前星历">
                <Space size={8} wrap>
                  <Text code className="mono-num">
                    {defaults.ephemeris.filename}
                  </Text>
                  <Tag className="mono-num">{defaults.ephemeris.id}</Tag>
                </Space>
              </Descriptions.Item>
              <Descriptions.Item label="覆盖范围">
                <Text className="mono-num">
                  {formatTime(defaults.ephemeris.first_epoch, 0)} ～{' '}
                  {formatTime(defaults.ephemeris.last_epoch, 0)} UTC
                </Text>
              </Descriptions.Item>
              <Descriptions.Item label="卫星记录">
                <Text code className="mono-num">
                  {defaults.ephemeris.records_approx}
                </Text>
              </Descriptions.Item>
            </Descriptions>
            <Alert
              style={{ marginTop: 10 }}
              type="info"
              showIcon
              message="任意时间仿真"
              description="时间在星历范围内时使用真实广播星历；超出范围时按设置自动外推到目标时刻。导航电文中的时间仍可被接收机解出，但外推轨道精度有限，精确测试请使用覆盖该时刻的星历。"
            />
          </>
        ) : (
          <Text type="secondary">尚未上传星历。</Text>
        )}
        {data && (
          <>
            <Divider />
            <Descriptions column={{ xs: 1, sm: 2 }} size="small" bordered>
              <Descriptions.Item label="项目根">
                <Text code className="mono-num">
                  {data.root}
                </Text>
              </Descriptions.Item>
              <Descriptions.Item label="监听">
                <Text code className="mono-num">
                  {data.host}:{data.port}
                </Text>
              </Descriptions.Item>
              <Descriptions.Item label="设备序列号">
                <Text code className="mono-num">
                  {data.device_serial}
                </Text>
              </Descriptions.Item>
              <Descriptions.Item label="TX">
                <Tag color={data.allow_tx ? 'warning' : 'default'} className="mono-num">
                  {data.allow_tx ? 'GNSS_ALLOW_TX=1' : 'dry-run'}
                </Tag>
              </Descriptions.Item>
              <Descriptions.Item label="FPGA MD5">
                <Text code className="mono-num">
                  {data.fpga_expected_md5}
                </Text>
              </Descriptions.Item>
              <Descriptions.Item label="前端产物">
                <Text code className="mono-num">
                  {data.web_dist}
                </Text>
              </Descriptions.Item>
            </Descriptions>
          </>
        )}
      </Card>
    </Space>
  )
}
