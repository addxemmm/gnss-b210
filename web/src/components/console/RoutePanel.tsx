import type { ReactNode } from 'react'
import { Button, Col, Collapse, Divider, InputNumber, Row, Space, Tag, Typography } from 'antd'
import {
  AimOutlined,
  ArrowDownOutlined,
  ArrowUpOutlined,
  CarOutlined,
  CompassOutlined,
  DashboardOutlined,
  DeleteOutlined,
  FlagOutlined,
  FolderOpenOutlined,
  NodeIndexOutlined,
  PlusOutlined,
  RocketOutlined,
  SaveOutlined,
  SendOutlined,
  ThunderboltOutlined,
  TruckOutlined,
  UserOutlined,
} from '@ant-design/icons'
import type { MotionPreset } from '../../lib/api'
import type { ParsedTrack } from '../../lib/trackImport'
import type { QueueSegment, SceneMode, Waypoint } from './ConsoleMap'
import TrackImportButton from './TrackImportButton'

const { Text } = Typography

export const PRESET_META: Record<string, { label: string; icon: ReactNode }> = {
  walking: { label: '步行', icon: <UserOutlined /> },
  cycling: { label: '骑行', icon: <DashboardOutlined /> },
  ebike: { label: '电助力', icon: <ThunderboltOutlined /> },
  motorcycle: { label: '摩托', icon: <SendOutlined /> },
  car_city: { label: '城市汽车', icon: <CarOutlined /> },
  car_highway: { label: '高速汽车', icon: <RocketOutlined /> },
  truck: { label: '卡车公交', icon: <TruckOutlined /> },
  train: { label: '火车', icon: <NodeIndexOutlined /> },
  drone: { label: '无人机', icon: <CompassOutlined /> },
  boat: { label: '船', icon: <FlagOutlined /> },
}

const QUEUE_COLORS = ['#1677ff', '#13c2c2', '#722ed1', '#eb2f96', '#fa8c16', '#52c41a']

export type RoutePanelProps = {
  mode: SceneMode
  point: { lat: number; lon: number; alt: number }
  defaultPoint: { lat: number; lon: number; alt: number }
  presets: MotionPreset[]
  preset: string
  motionSpeed: number | null
  motionAccel: number | null
  motionDecel: number | null
  stopAtEnd: number | null
  climbM: number | null
  routeDistance: number
  routeDuration: number | null
  queue: QueueSegment[]
  currentSegment: QueueSegment | null
  segmentsCount: number
  waypoints: Waypoint[]
  hasRoute: boolean
  onChangeStaticPoint: (p: { lat: number; lon: number; alt: number }) => void
  onChangePreset: (preset: string) => void
  onChangeMotionSpeed: (v: number | null) => void
  onChangeMotionAccel: (v: number | null) => void
  onChangeMotionDecel: (v: number | null) => void
  onChangeStopAtEnd: (v: number | null) => void
  onChangeClimb: (v: number | null) => void
  onResetMotionOverrides: () => void
  onAddCurrentToQueue: () => void
  onMoveQueueSegment: (index: number, dir: -1 | 1) => void
  onRemoveQueueSegment: (id: string) => void
  onUpdateQueueSegment: (
    id: string,
    patch: Partial<Pick<QueueSegment, 'speed_mps' | 'stop_s'>>,
  ) => void
  onClearQueue: () => void
  onRemoveWaypoint: (idx: number) => void
  onOpenLoadRoute: () => void
  onOpenSaveQueue: () => void
  onImportTrack: (track: ParsedTrack, fileName: string) => void
}

export default function RoutePanel({
  mode,
  point,
  defaultPoint,
  presets,
  preset,
  motionSpeed,
  motionAccel,
  motionDecel,
  stopAtEnd,
  climbM,
  routeDistance,
  routeDuration,
  queue,
  currentSegment,
  segmentsCount,
  waypoints,
  hasRoute,
  onChangeStaticPoint,
  onChangePreset,
  onChangeMotionSpeed,
  onChangeMotionAccel,
  onChangeMotionDecel,
  onChangeStopAtEnd,
  onChangeClimb,
  onResetMotionOverrides,
  onAddCurrentToQueue,
  onMoveQueueSegment,
  onRemoveQueueSegment,
  onUpdateQueueSegment,
  onClearQueue,
  onRemoveWaypoint,
  onOpenLoadRoute,
  onOpenSaveQueue,
  onImportTrack,
}: RoutePanelProps) {
  const activePreset = presets.find((p) => p.id === preset)

  if (mode === 'static') {
    return (
      <div className="side-tab-body">
        <Space direction="vertical" size={6} style={{ width: '100%' }}>
          <Space style={{ width: '100%', justifyContent: 'space-between' }}>
            <Text type="secondary" style={{ fontSize: 11.5 }}>
              点击地图选点，或直接输入 WGS84 坐标
            </Text>
            <Button
              size="small"
              icon={<AimOutlined />}
              onClick={() => onChangeStaticPoint({ ...defaultPoint })}
            >
              默认点
            </Button>
          </Space>
          <Space size={6} wrap className="track-import-row">
            <TrackImportButton onImport={onImportTrack} />
            <Text type="secondary" style={{ fontSize: 11 }}>
              导入后自动切到路径模式
            </Text>
          </Space>
          <InputNumber
            size="small"
            className="mono-num"
            addonBefore="纬度"
            min={-90}
            max={90}
            step={0.000001}
            value={point.lat}
            style={{ width: '100%' }}
            onChange={(v) => onChangeStaticPoint({ ...point, lat: v ?? point.lat })}
          />
          <InputNumber
            size="small"
            className="mono-num"
            addonBefore="经度"
            min={-180}
            max={180}
            step={0.000001}
            value={point.lon}
            style={{ width: '100%' }}
            onChange={(v) => onChangeStaticPoint({ ...point, lon: v ?? point.lon })}
          />
          <InputNumber
            size="small"
            className="mono-num"
            addonBefore="海拔"
            addonAfter="m"
            min={-500}
            max={20000}
            step={1}
            value={point.alt}
            style={{ width: '100%' }}
            onChange={(v) => onChangeStaticPoint({ ...point, alt: v ?? point.alt })}
          />
          <Text type="secondary" style={{ fontSize: 11.5 }}>
            右键地图可直接启动静态模拟；当前点已同步到下方发射栏。
          </Text>
        </Space>
      </div>
    )
  }

  return (
    <div className="side-tab-body">
      <Space size={6} wrap className="track-import-row">
        <TrackImportButton onImport={onImportTrack} />
        <Text type="secondary" style={{ fontSize: 11 }}>
          GPX / KML / NMEA 将替换当前路径
        </Text>
      </Space>
      <div className="preset-grid">
        {presets.map((p) => {
          const meta = PRESET_META[p.id] ?? { label: p.name, icon: <CarOutlined /> }
          return (
            <button
              key={p.id}
              type="button"
              className={`preset-btn ${preset === p.id ? 'active' : ''}`}
              onClick={() => onChangePreset(p.id)}
              title={`${meta.label} · ${p.target_speed_mps} m/s`}
            >
              <span className="preset-emoji">{meta.icon}</span>
              <span>{meta.label}</span>
            </button>
          )
        })}
      </div>

      <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginTop: 4 }}>
        当前预设目标速度{' '}
        <span className="mono-num">{activePreset?.target_speed_mps ?? '—'} m/s</span>
        ，加减速由后端自动规划。
      </Text>

      <Collapse
        ghost
        size="small"
        items={[
          {
            key: 'motion',
            label: (
              <Text type="secondary" style={{ fontSize: 11.5 }}>
                高级运动参数（速度 / 加减速 / 终点停留）
              </Text>
            ),
            children: (
              <Space direction="vertical" size={6} style={{ width: '100%' }}>
                <Row gutter={8}>
                  <Col span={12}>
                    <Text type="secondary" style={{ fontSize: 11 }}>
                      目标速度 m/s
                      {motionSpeed != null ? (
                        <span className="mono-num">
                          （{(motionSpeed * 3.6).toFixed(0)} km/h）
                        </span>
                      ) : (
                        ''
                      )}
                    </Text>
                    <InputNumber
                      size="small"
                      className="mono-num"
                      min={0.2}
                      max={100}
                      step={0.5}
                      style={{ width: '100%' }}
                      value={motionSpeed}
                      placeholder={`预设 ${activePreset?.target_speed_mps ?? ''}`}
                      onChange={(v) => onChangeMotionSpeed(v ?? null)}
                    />
                  </Col>
                  <Col span={12}>
                    <Text type="secondary" style={{ fontSize: 11 }}>
                      终点停留 s
                    </Text>
                    <InputNumber
                      size="small"
                      className="mono-num"
                      min={0}
                      max={3600}
                      step={5}
                      style={{ width: '100%' }}
                      value={stopAtEnd}
                      placeholder="0"
                      onChange={(v) => onChangeStopAtEnd(v ?? null)}
                    />
                  </Col>
                </Row>
                <Row gutter={8}>
                  <Col span={12}>
                    <Text type="secondary" style={{ fontSize: 11 }}>
                      加速度 m/s²
                    </Text>
                    <InputNumber
                      size="small"
                      className="mono-num"
                      min={0.1}
                      max={10}
                      step={0.1}
                      style={{ width: '100%' }}
                      value={motionAccel}
                      placeholder={`预设 ${activePreset?.accel_mps2 ?? ''}`}
                      onChange={(v) => onChangeMotionAccel(v ?? null)}
                    />
                  </Col>
                  <Col span={12}>
                    <Text type="secondary" style={{ fontSize: 11 }}>
                      减速度 m/s²
                    </Text>
                    <InputNumber
                      size="small"
                      className="mono-num"
                      min={0.1}
                      max={10}
                      step={0.1}
                      style={{ width: '100%' }}
                      value={motionDecel}
                      placeholder={`预设 ${activePreset?.decel_mps2 ?? ''}`}
                      onChange={(v) => onChangeMotionDecel(v ?? null)}
                    />
                  </Col>
                </Row>
                <Row gutter={8}>
                  <Col span={12}>
                    <Text type="secondary" style={{ fontSize: 11 }}>
                      总爬升 m（-5000..5000）
                    </Text>
                    <InputNumber
                      size="small"
                      className="mono-num"
                      min={-5000}
                      max={5000}
                      step={10}
                      style={{ width: '100%' }}
                      value={climbM}
                      placeholder="0"
                      onChange={(v) => onChangeClimb(v ?? null)}
                    />
                  </Col>
                  <Col span={12}>
                    <Text type="secondary" style={{ fontSize: 11 }}>
                      当前高程摘要
                    </Text>
                    <Text className="mono-num" style={{ fontSize: 12 }}>
                      {climbM && climbM !== 0
                        ? `${climbM > 0 ? '+' : ''}${climbM} m`
                        : '平坦'}
                    </Text>
                  </Col>
                </Row>
                <Button size="small" onClick={onResetMotionOverrides}>
                  按预设重置
                </Button>
              </Space>
            ),
          },
        ]}
      />

      {(hasRoute || (climbM ?? 0) !== 0) && (
        <div className="route-summary">
          <span>
            总距离 <b className="mono-num">{(routeDistance / 1000).toFixed(2)} km</b>
          </span>
          <span>
            预计耗时{' '}
            <b className="mono-num">
              {routeDuration ? `${Math.round(routeDuration)} s` : '待规划'}
            </b>
          </span>
          <span>
            高程{' '}
            <b className="mono-num">
              {climbM && climbM !== 0 ? `${climbM > 0 ? '+' : ''}${climbM} m` : '平坦'}
            </b>
          </span>
        </div>
      )}

      <Divider style={{ margin: '6px 0 4px' }} />

      <Space style={{ width: '100%', justifyContent: 'space-between' }}>
        <Text strong>
          路径队列{segmentsCount > 0 ? ` · ${segmentsCount} 段` : ''}
        </Text>
        <Space size={4}>
          <Button size="small" icon={<FolderOpenOutlined />} onClick={onOpenLoadRoute}>
            已存
          </Button>
          <Button size="small" icon={<SaveOutlined />} disabled={!hasRoute} onClick={onOpenSaveQueue}>
            保存
          </Button>
        </Space>
      </Space>

      {segmentsCount === 0 ? (
        <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginTop: 4 }}>
          地图点两下自动规划，右键可设置起点/终点；规划好点「加入队列」可拼接多段路径。
        </Text>
      ) : (
        <div className="queue-list">
          {queue.map((seg, i) => (
            <div key={seg.id} className="queue-row">
              <Tag color={QUEUE_COLORS[i % QUEUE_COLORS.length]} className="mono-num">
                {i + 1}
              </Tag>
              <span className="queue-meta">
                <b className="mono-num">{(seg.distance_m / 1000).toFixed(2)} km</b>
                <br />
                <span className="mono-num">
                  {seg.start.lat.toFixed(4)}, {seg.start.lon.toFixed(4)} → {seg.end.lat.toFixed(4)},{' '}
                  {seg.end.lon.toFixed(4)}
                </span>
              </span>
              <div className="queue-motion">
                <InputNumber
                  size="small"
                  className="mono-num"
                  min={0.2}
                  max={100}
                  step={0.5}
                  style={{ width: 64 }}
                  value={seg.speed_mps}
                  placeholder="速度"
                  onChange={(v) =>
                    onUpdateQueueSegment(seg.id, {
                      speed_mps: v == null ? undefined : Number(v),
                    })
                  }
                />
                <InputNumber
                  size="small"
                  className="mono-num"
                  min={0}
                  max={3600}
                  step={5}
                  style={{ width: 58 }}
                  value={seg.stop_s}
                  placeholder="停 s"
                  onChange={(v) =>
                    onUpdateQueueSegment(seg.id, {
                      stop_s: v == null ? undefined : Number(v),
                    })
                  }
                />
              </div>
              <Space size={0}>
                <Button
                  type="text"
                  size="small"
                  icon={<ArrowUpOutlined />}
                  disabled={i === 0}
                  onClick={() => onMoveQueueSegment(i, -1)}
                />
                <Button
                  type="text"
                  size="small"
                  icon={<ArrowDownOutlined />}
                  disabled={i === queue.length - 1}
                  onClick={() => onMoveQueueSegment(i, 1)}
                />
                <Button
                  type="text"
                  size="small"
                  danger
                  icon={<DeleteOutlined />}
                  onClick={() => onRemoveQueueSegment(seg.id)}
                />
              </Space>
            </div>
          ))}

          {currentSegment && (
            <div className="queue-row queue-row-current">
              <Tag color="cyan">新</Tag>
              <span className="queue-meta">
                <b className="mono-num">{(currentSegment.distance_m / 1000).toFixed(2)} km</b>
                <br />
                待加入队列
              </span>
              <Button
                size="small"
                type="primary"
                ghost
                icon={<PlusOutlined />}
                onClick={onAddCurrentToQueue}
              >
                加入
              </Button>
            </div>
          )}
        </div>
      )}

      {segmentsCount > 0 && (
        <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 2 }}>
          每段可单独设置速度（m/s）和停留（s）；留空使用运动预设。
        </Text>
      )}

      {queue.length > 0 && (
        <Button
          size="small"
          danger
          icon={<DeleteOutlined />}
          style={{ marginTop: 4 }}
          onClick={onClearQueue}
        >
          清空路径队列
        </Button>
      )}

      {queue.length === 0 && waypoints.length > 0 && (
        <div className="waypoint-list">
          {waypoints.map((w, i) => (
            <div key={`${w.lat}-${w.lon}-${i}`} className="waypoint-row">
              <Tag color="blue" className="mono-num">
                {i + 1}
              </Tag>
              <span className="mono-num">
                {w.lat.toFixed(5)}, {w.lon.toFixed(5)}
              </span>
              <Button
                type="text"
                size="small"
                danger
                icon={<DeleteOutlined />}
                onClick={() => onRemoveWaypoint(i)}
              />
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
