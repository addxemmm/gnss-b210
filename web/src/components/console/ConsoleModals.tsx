import type { FormInstance } from 'antd'
import { Col, Form, Input, InputNumber, Modal, Row, Select, Space, Switch, Typography } from 'antd'
import type { QuickDefaults, QuickDefaultsResolved, RouteItem } from '../../lib/api'
import { WIDEBAND, SAMPLE_RATE_OPTIONS } from '../../lib/deviceCapabilities'

const { Text } = Typography

export type ConsoleModalsProps = {
  defaultsOpen: boolean
  onCloseDefaults: () => void
  form: FormInstance<QuickDefaults>
  defaults: QuickDefaultsResolved | undefined
  onSaveDefaults: () => void
  saveQueueOpen: boolean
  onCloseSaveQueue: () => void
  queueName: string
  onChangeQueueName: (name: string) => void
  onSaveQueue: () => void
  hasRoute: boolean
  segmentsCount: number
  combinedDistance: number
  loadRouteOpen: boolean
  onCloseLoadRoute: () => void
  routes: RouteItem[]
  onLoadRoute: (route: RouteItem) => void
}

/** Defaults + route save/load dialogs, split out of the console page. */
export default function ConsoleModals({
  defaultsOpen,
  onCloseDefaults,
  form,
  defaults,
  onSaveDefaults,
  saveQueueOpen,
  onCloseSaveQueue,
  queueName,
  onChangeQueueName,
  onSaveQueue,
  hasRoute,
  segmentsCount,
  combinedDistance,
  loadRouteOpen,
  onCloseLoadRoute,
  routes,
  onLoadRoute,
}: ConsoleModalsProps) {
  return (
    <>
      <Modal
        title="默认参数（保存后所有任务复用）"
        open={defaultsOpen}
        onCancel={onCloseDefaults}
        onOk={onSaveDefaults}
        okText="保存"
        width={560}
      >
        <Form form={form} layout="vertical" style={{ marginTop: 12 }}>
          <Form.Item name="ephemeris_id" label="星历文件">
            <Select
              allowClear
              placeholder={
                defaults?.ephemeris
                  ? `自动使用最新：${defaults.ephemeris.filename}`
                  : '自动使用最新上传'
              }
              options={(defaults?.available_ephemeris ?? []).map((e) => ({
                value: e.id,
                label: `${e.filename} · ${e.first_epoch?.slice(0, 16).replace('T', ' ') ?? ''}`,
              }))}
            />
          </Form.Item>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item name="duration_s" label="默认时长 s">
                <InputNumber min={5} max={600} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item name="cn0" label="C/N0 dB-Hz">
                <InputNumber min={20} max={60} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item
                name="fs"
                label="采样率 Msps"
                extra={`25 Msps / MCR ${WIDEBAND.mcrHz / 1e6} MHz 用于宽带 B1I+L1+E1，需 /dev/shm ≥ ${WIDEBAND.minShmGb} GB`}
              >
                <Select options={[...SAMPLE_RATE_OPTIONS]} />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item name="gain" label="默认增益 dB（链路模式会覆盖）">
                <InputNumber min={0} max={89.75} step={0.25} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item name="max_sat" label="最多卫星数">
                <InputNumber min={4} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item name="bds_max_sat" label="BeiDou 最多卫星数">
                <InputNumber min={4} max={32} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={12}>
            <Col span={12}>
              <Form.Item name="atten_db" label="数字衰减 dB（手机贴太近才用）">
                <InputNumber min={0} max={90} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
            <Col span={12}>
              <Form.Item name="route_hold_s" label="路线起始保持 s">
                <InputNumber min={0} max={300} style={{ width: '100%' }} />
              </Form.Item>
            </Col>
          </Row>
          <Form.Item name="elev_mask" label="仰角门限 deg">
            <InputNumber min={0} max={45} style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item name="start_mode" label="信号起始时间">
            <Select
              options={[
                { value: 'now', label: '当前时间（实时，推荐手机测试）' },
                { value: 'ephemeris', label: '星历有效期中点（可重复）' },
                { value: 'custom', label: '自定义' },
              ]}
            />
          </Form.Item>
          <Form.Item noStyle shouldUpdate={(a, b) => a.start_mode !== b.start_mode}>
            {({ getFieldValue }) =>
              getFieldValue('start_mode') === 'custom' ? (
                <Form.Item name="start" label="自定义起始时间（UTC ISO）">
                  <Input placeholder="2026-11-22T12:00:00Z" />
                </Form.Item>
              ) : null
            }
          </Form.Item>
          <Form.Item name="tx_after_generate" label="生成后立即发射" valuePropName="checked">
            <Switch />
          </Form.Item>
          <Form.Item name="loop" label="默认持续发射（直到手动停止）" valuePropName="checked">
            <Switch />
          </Form.Item>
        </Form>
      </Modal>

      <Modal
        title="保存路径队列"
        open={saveQueueOpen}
        onCancel={onCloseSaveQueue}
        onOk={onSaveQueue}
        okText="保存"
        okButtonProps={{ disabled: !hasRoute }}
      >
        <Space direction="vertical" size={8} style={{ width: '100%', marginTop: 10 }}>
          <Input
            value={queueName}
            onChange={(e) => onChangeQueueName(e.target.value)}
            placeholder={`route-${new Date().toISOString().slice(0, 10)}`}
            onPressEnter={onSaveQueue}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            <span className="mono-num">
              {segmentsCount} 段 · {(combinedDistance / 1000).toFixed(2)} km
            </span>{' '}
            · 保存后可在「已存」里重新加载。
          </Text>
        </Space>
      </Modal>

      <Modal
        title="已保存的路径"
        open={loadRouteOpen}
        onCancel={onCloseLoadRoute}
        footer={null}
        width={520}
      >
        <div className="route-picker">
          {routes.length === 0 ? (
            <Text type="secondary">还没有保存的路径。规划好路线后点「保存」。</Text>
          ) : (
            routes.map((route) => (
              <button
                key={route.id}
                type="button"
                className="route-pick-row"
                onClick={() => onLoadRoute(route)}
              >
                <span className="route-pick-name">{route.name ?? route.id}</span>
                <span className="route-pick-meta mono-num">
                  {(route.distance_m / 1000).toFixed(2)} km ·{' '}
                  {Math.max(1, Math.round(route.duration_s / 60))} min
                </span>
              </button>
            ))
          )}
        </div>
      </Modal>
    </>
  )
}
