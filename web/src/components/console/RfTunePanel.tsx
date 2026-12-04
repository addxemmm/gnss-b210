import { Button, Input, Segmented, Slider, Space, Switch, Tag, Tooltip, Typography } from 'antd'
import { AimOutlined, QuestionCircleOutlined, WarningOutlined } from '@ant-design/icons'
import { WIDEBAND, isWidebandSignal } from '../../lib/deviceCapabilities'
import type { IonoModel, TropoModel } from '../../lib/api'
import type { ImpairmentControls } from '../../lib/impairments'
import ImpairmentsPanel from './ImpairmentsPanel'
import {
  RF_LINK_MODES,
  linkGainFor,
  linkGainMismatch,
  type RfLinkMode,
} from '../../lib/linkMode'

const { Text } = Typography

export const GAIN_PRESETS = [
  { label: '近场 45 dB', value: 45 },
  { label: '屏蔽箱 85 dB', value: 85 },
  { label: 'B1I 长跑 89.75 dB', value: 89.75 },
] as const

export type RfTunePanelProps = {
  signal: string
  effCn0: number
  effGain: number
  effAtten: number
  txChannel: 0 | 1
  qzssIgnoreHealth: boolean
  outageRaw: string
  outageError?: string
  hasActiveProfile: boolean
  warnings?: string[]
  rfWarnings?: string[]
  gainMin?: number
  gainMax?: number
  txChannels?: number
  capabilityIssues?: string[]
  driverName?: string
  plannedDrivers?: string[]
  linkMode: RfLinkMode
  running?: boolean
  onlineGain?: number
  ionoModel: IonoModel
  tropoModel: TropoModel
  impairments: ImpairmentControls
  onApplyGain?: (gain: number) => void
  onChangeCn0: (v: number) => void
  onChangeGain: (v: number) => void
  onChangeAtten: (v: number) => void
  onChangeTxChannel: (ch: 0 | 1) => void
  onChangeQzssIgnoreHealth: (v: boolean) => void
  onChangeOutageRaw: (v: string) => void
  onChangeLinkMode: (mode: RfLinkMode) => void
  onChangeIonoModel: (mode: IonoModel) => void
  onChangeTropoModel: (mode: TropoModel) => void
  onUseTokyoCoords?: () => void
  onResetProfile: () => void
}

export default function RfTunePanel({
  signal,
  effCn0,
  effGain,
  effAtten,
  txChannel,
  qzssIgnoreHealth,
  outageRaw,
  outageError,
  hasActiveProfile,
  warnings,
  rfWarnings,
  gainMin = 0,
  gainMax = 89.75,
  txChannels = 2,
  capabilityIssues,
  driverName,
  plannedDrivers,
  linkMode,
  running = false,
  onlineGain,
  ionoModel,
  tropoModel,
  impairments,
  onApplyGain,
  onChangeCn0,
  onChangeGain,
  onChangeAtten,
  onChangeTxChannel,
  onChangeQzssIgnoreHealth,
  onChangeOutageRaw,
  onChangeLinkMode,
  onChangeIonoModel,
  onChangeTropoModel,
  onUseTokyoCoords,
  onResetProfile,
}: RfTunePanelProps) {
  const isQzss = signal.includes('QZSS')
  const isWideband = isWidebandSignal(signal)
  const mismatch = linkGainMismatch(linkMode, signal, effGain)

  return (
    <div className="side-tab-body">
      {driverName ? (
        <Text type="secondary" style={{ fontSize: 11.5 }}>
          当前 SDR：{driverName}
          {plannedDrivers?.length
            ? `；规划：${plannedDrivers.join('、')}（未实现）`
            : ''}
        </Text>
      ) : null}

      <div className={`rf-link-mode rf-link-mode-${linkMode}`}>
        <Space style={{ width: '100%', justifyContent: 'space-between' }}>
          <Space size={6}>
            <Text type="secondary" style={{ fontSize: 12 }}>
              RF 链路模式
            </Text>
            <Tag
              color={linkMode === 'near_field' ? 'blue' : 'volcano'}
              className="mono-num"
              style={{ marginInlineEnd: 0 }}
            >
              {linkMode === 'near_field' ? '近场直连' : '屏蔽箱 + 衰减链'}
            </Tag>
          </Space>
          <Tooltip title={RF_LINK_MODES[linkMode].hint}>
            <QuestionCircleOutlined style={{ color: '#64748b', cursor: 'help' }} />
          </Tooltip>
        </Space>
        <Segmented
          block
          size="small"
          value={linkMode}
          onChange={(v) => onChangeLinkMode(v as RfLinkMode)}
          options={[
            { label: '近场 45 dB', value: 'near_field' },
            { label: '屏蔽箱 85/89.75 dB', value: 'shield_box' },
          ]}
        />
        <Text type="secondary" style={{ fontSize: 11 }}>
          {RF_LINK_MODES[linkMode].hint}
        </Text>
        {mismatch ? (
          <Text type="warning" style={{ fontSize: 11 }}>
            <WarningOutlined /> 当前增益 {effGain} dB 与链路模式不一致，点「按链路重置」。
          </Text>
        ) : null}
      </div>

      {isWideband ? (
        <div className="wideband-hint">
          <Text style={{ fontSize: 11.5 }}>
            宽带合路中心 <b className="mono-num">{WIDEBAND.centerMhz} MHz</b>（B1I -7.161 /
            L1+E1 +7.161 MHz）· 建议 <b className="mono-num">{WIDEBAND.minFsHz / 1e6}–{WIDEBAND.preferredFsHz / 1e6} Msps</b>
            {' '}· MCR <b className="mono-num">{WIDEBAND.mcrHz / 1e6} MHz</b> · /dev/shm ≥{' '}
            <b className="mono-num">{WIDEBAND.minShmGb} GB</b>
          </Text>
        </div>
      ) : null}

      <div className="atmo-box">
        <Space style={{ width: '100%', justifyContent: 'space-between', marginBottom: 4 }}>
          <Space size={4}>
            <Text style={{ fontSize: 12, fontWeight: 600 }}>
              大气传播模型 <span className="mono-num" style={{ color: 'var(--text-muted)' }}>(M15-1)</span>
            </Text>
            <Tooltip
              title={
                <span>
                  GPS L1 / GAL E1 的电离层群时延在实验室链路中通常为 5–15 m 等效距离，
                  对流层天顶延迟约 2.3 m（海平面）。Klobuchar 使用广播电离层系数；
                  星历缺少 ION 头时回落 default_daytime 模型。对流层采用 Saastamoinen 海平面气压/湿度。
                  发射中不支持热切换，改动将在下一次任务生效。
                </span>
              }
            >
              <QuestionCircleOutlined style={{ color: '#64748b', cursor: 'help' }} />
            </Tooltip>
          </Space>
          {running ? <Tag color="processing" style={{ marginInlineEnd: 0 }}>下次任务生效</Tag> : null}
        </Space>
        <div className="atmo-row">
          <Text type="secondary" style={{ fontSize: 11.5, width: 52 }}>
            电离层
          </Text>
          <Segmented
            size="small"
            block
            disabled={running}
            value={ionoModel}
            onChange={(v) => onChangeIonoModel(v as IonoModel)}
            options={[
              { label: '关闭', value: 'off' },
              { label: 'Klobuchar', value: 'klobuchar' },
            ]}
          />
        </div>
        <div className="atmo-row">
          <Text type="secondary" style={{ fontSize: 11.5, width: 52 }}>
            对流层
          </Text>
          <Segmented
            size="small"
            block
            disabled={running}
            value={tropoModel}
            onChange={(v) => onChangeTropoModel(v as TropoModel)}
            options={[
              { label: '关闭', value: 'off' },
              { label: 'Saastamoinen', value: 'saastamoinen' },
            ]}
          />
        </div>
        <Text type="secondary" style={{ fontSize: 11 }}>
          {ionoModel === 'klobuchar' || tropoModel === 'saastamoinen'
            ? `已启用：${[ionoModel === 'klobuchar' ? 'Klobuchar 电离层' : null, tropoModel === 'saastamoinen' ? 'Saastamoinen 对流层' : null].filter(Boolean).join(' + ')}；接收机解算将看到更接近真实的对流层/电离层延迟。`
            : '当前为纯几何距离（无大气延迟），适合台架定量对标。'}
        </Text>
      </div>

      <ImpairmentsPanel {...impairments} running={running} />

      <div>
        <Space style={{ width: '100%', justifyContent: 'space-between' }}>
          <Text type="secondary" style={{ fontSize: 12 }}>
            C/N0 载噪比
          </Text>
          <Tag color="blue" className="mono-num" style={{ marginInlineEnd: 0 }}>
            {effCn0} dB-Hz
          </Tag>
        </Space>
        <Slider
          min={25}
          max={55}
          value={effCn0}
          onChange={onChangeCn0}
          tooltip={{ formatter: (v) => `${v} dB-Hz` }}
        />
      </div>

      <div>
        <Space style={{ width: '100%', justifyContent: 'space-between' }}>
          <Text type="secondary" style={{ fontSize: 12 }}>
            发射增益（{gainMin}–{gainMax} dB）
          </Text>
          <Space size={4}>
            {running ? (
              <Tooltip title="发射中：拖动结束即通过 POST /quick/gain 在线生效（不重启流）">
                <Tag color="processing" style={{ marginInlineEnd: 0 }}>
                  在线生效
                </Tag>
              </Tooltip>
            ) : null}
            <Tag color="geekblue" className="mono-num" style={{ marginInlineEnd: 0 }}>
              {running && typeof onlineGain === 'number' ? `${onlineGain} dB` : `${effGain} dB`}
            </Tag>
          </Space>
        </Space>
        <Slider
          min={gainMin}
          max={gainMax}
          step={0.25}
          value={running && typeof onlineGain === 'number' ? onlineGain : effGain}
          onChange={onChangeGain}
          onChangeComplete={running ? onApplyGain : undefined}
          tooltip={{ formatter: (v) => `${v} dB` }}
        />
        <Space size={4} wrap style={{ marginTop: 2 }}>
          {GAIN_PRESETS.map((preset) => (
            <Button
              key={preset.value}
              size="small"
              type={effGain === preset.value ? 'primary' : 'default'}
              disabled={preset.value > gainMax}
              onClick={() => {
                onChangeGain(preset.value)
                if (running) onApplyGain?.(preset.value)
              }}
            >
              {preset.label}
            </Button>
          ))}
          {mismatch ? (
            <Button size="small" onClick={() => onChangeGain(linkGainFor(linkMode, signal))}>
              按链路重置
            </Button>
          ) : null}
        </Space>
      </div>

      <div>
        <Space style={{ width: '100%', justifyContent: 'space-between' }}>
          <Text type="secondary" style={{ fontSize: 12 }}>
            数字衰减（贴近接收机时调大）
          </Text>
          <Tag className="mono-num" style={{ marginInlineEnd: 0 }}>
            {effAtten} dB
          </Tag>
        </Space>
        <Slider
          min={0}
          max={80}
          value={effAtten}
          onChange={onChangeAtten}
          tooltip={{ formatter: (v) => `${v} dB` }}
        />
      </div>

      <div>
        <Space style={{ width: '100%', justifyContent: 'space-between', marginBottom: 4 }}>
          <Text type="secondary" style={{ fontSize: 12 }}>
            TX 发射端口
          </Text>
          <Text type="secondary" style={{ fontSize: 11 }}>
            两路共用 TX LO，仅选择发射端口
          </Text>
        </Space>
        <Segmented
          block
          size="small"
          value={txChannel}
          onChange={(v) => onChangeTxChannel(v as 0 | 1)}
          options={[
            { label: 'CH0 (TX/RX A)', value: 0 },
            { label: 'CH1 (TX/RX B)', value: 1, disabled: txChannels < 2 },
          ]}
        />
      </div>

      {isQzss && (
        <div className="qzss-health-box">
          <Space style={{ width: '100%', justifyContent: 'space-between' }}>
            <Space size={4}>
              <Text style={{ fontSize: 12, fontWeight: 500 }}>
                台架强制健康位 (<span className="mono-num">--qzss-ignore-health</span>)
              </Text>
              <Tooltip title="强制将 QZSS 导航电文卫星健康标志置为健康（0），避免部分测试接收机在实验室/台架星历下因健康位拒收 QZSS L1 C/A。">
                <QuestionCircleOutlined style={{ color: '#d97706', cursor: 'help' }} />
              </Tooltip>
            </Space>
            <Switch size="small" checked={qzssIgnoreHealth} onChange={onChangeQzssIgnoreHealth} />
          </Space>
          {onUseTokyoCoords ? (
            <Space style={{ width: '100%', justifyContent: 'space-between', marginTop: 4 }}>
              <Text type="secondary" style={{ fontSize: 11 }}>
                QZSS 需东京纬度才可见：35.6762, 139.6503, 40 m
              </Text>
              <Button size="small" icon={<AimOutlined />} onClick={onUseTokyoCoords}>
                东京一键坐标
              </Button>
            </Space>
          ) : null}
        </div>
      )}

      <div>
        <Space style={{ width: '100%', justifyContent: 'space-between', marginBottom: 4 }}>
          <Text type="secondary" style={{ fontSize: 12 }}>
            遮挡窗口 (s)
          </Text>
          <Tooltip title="隧道/遮挡重捕获测试：输入 开始秒:结束秒（多个用逗号分隔，如 90:105），期间仅压制卫星信号保留底噪与相位连续性。">
            <QuestionCircleOutlined style={{ color: '#64748b', cursor: 'help' }} />
          </Tooltip>
        </Space>
        <Input
          size="small"
          allowClear
          className="mono-num"
          placeholder="例如 90:105（留空表示不遮挡）"
          value={outageRaw}
          status={outageError ? 'error' : undefined}
          onChange={(e) => onChangeOutageRaw(e.target.value)}
        />
        {outageError ? (
          <Text type="danger" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
            {outageError}
          </Text>
        ) : null}
      </div>

      <Button block size="small" onClick={onResetProfile} disabled={!hasActiveProfile}>
        恢复 {signal} 推荐参数
      </Button>

      <Text type="secondary" style={{ fontSize: 11, display: 'block' }}>
        这些值只影响本次任务；长期默认值在「快速默认」里改。
      </Text>

      {capabilityIssues?.length ? (
        <div className="side-warnings">
          {capabilityIssues.map((w) => (
            <Text key={w} type="danger" style={{ fontSize: 11.5, display: 'block' }}>
              <WarningOutlined style={{ marginRight: 5 }} />
              {w}
            </Text>
          ))}
        </div>
      ) : null}

      {rfWarnings?.length ? (
        <div className="side-warnings">
          {rfWarnings.map((w) => (
            <Text key={w} type="warning" style={{ fontSize: 11.5, display: 'block' }}>
              <WarningOutlined style={{ marginRight: 5 }} />
              {w}
            </Text>
          ))}
        </div>
      ) : null}

      {warnings?.length ? (
        <div className="side-warnings">
          {warnings.map((w) => (
            <Text key={w} type="secondary" style={{ fontSize: 11.5 }}>
              <WarningOutlined style={{ color: '#d97706', marginRight: 5 }} />
              {w}
            </Text>
          ))}
        </div>
      ) : null}
    </div>
  )
}
