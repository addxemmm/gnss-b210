import { useMemo } from 'react'
import { Button, Card, Space, Select, Tag, Tooltip, Typography } from 'antd'
import { ExperimentOutlined, SettingOutlined } from '@ant-design/icons'
import type { EphemerisMeta, GnssCapabilities, GnssSignal, SignalProfile } from '../../lib/api'
import { CONSTELLATION_META, fmtRateMsps } from '../../lib/format'
import type { SceneMode } from './ConsoleMap'

const { Text } = Typography

export type SignalPickerCardProps = {
  mode: SceneMode
  signal: string
  caps: GnssCapabilities | null
  profiles: Record<string, SignalProfile>
  activeProfile?: SignalProfile
  signalInfo?: GnssSignal
  signalImplemented: boolean
  effFsUsed: number
  effDuration: number
  effCn0: number
  effGain: number
  effAtten: number
  effLoop: boolean
  defaultEph?: EphemerisMeta | null
  profileApplied: string | null
  onChangeSignal: (sig: string) => void
  onApplyProfile: (sig: string) => void
  onOpenDefaults: () => void
  onOpenSettings: () => void
  onOpenEphemeris: () => void
}

export default function SignalPickerCard({
  mode,
  signal,
  caps,
  profiles,
  activeProfile,
  signalInfo,
  signalImplemented,
  effFsUsed,
  effDuration,
  effCn0,
  effGain,
  effAtten,
  effLoop,
  defaultEph,
  profileApplied,
  onChangeSignal,
  onApplyProfile,
  onOpenDefaults,
  onOpenSettings,
  onOpenEphemeris,
}: SignalPickerCardProps) {
  const implementedSignals = useMemo(
    () => (caps?.signals ?? []).filter((s) => s.status === 'implemented'),
    [caps],
  )

  const plannedSignals = useMemo(
    () => (caps?.signals ?? []).filter((s) => s.status !== 'implemented'),
    [caps],
  )

  const signalGroups = useMemo(() => {
    const map = new Map<string, GnssSignal[]>()
    for (const s of implementedSignals) {
      const list = map.get(s.system)
      if (list) list.push(s)
      else map.set(s.system, [s])
    }
    return [...map.entries()]
      .sort(
        (a, b) =>
          (CONSTELLATION_META[a[0]]?.order ?? 99) - (CONSTELLATION_META[b[0]]?.order ?? 99),
      )
      .map(([system, signals]) => ({
        system,
        label: CONSTELLATION_META[system]?.label ?? system,
        dot: CONSTELLATION_META[system]?.dot ?? system.toLowerCase(),
        signals,
      }))
  }, [implementedSignals])

  const activeSystem = useMemo(
    () =>
      implementedSignals.find((s) => `${s.system} ${s.signal}` === signal)?.system ??
      signalGroups[0]?.system ??
      'GPS',
    [implementedSignals, signal, signalGroups],
  )
  const activeGroup = signalGroups.find((g) => g.system === activeSystem)

  const capabilitiesTooltip = useMemo(() => {
    if (!caps || caps.signals.length === 0) {
      return (
        <div style={{ fontSize: 12, lineHeight: 1.6 }}>
          支持 GPS、Galileo、BeiDou 北斗、GLONASS、QZSS 等多星座基带信号（正在加载能力列表…）。
        </div>
      )
    }
    const implBySystem = signalGroups
      .map((g) => `${g.label}: ${g.signals.map((s) => s.signal).join(' / ')}`)
      .join('；')
    const plannedText = plannedSignals.length
      ? `规划中：${plannedSignals.map((s) => `${s.system} ${s.signal}`).join('、')}`
      : ''
    return (
      <div style={{ fontSize: 12, lineHeight: 1.6 }}>
        <div>
          已实现（{implementedSignals.length} 项）：{implBySystem}
        </div>
        {plannedText && <div style={{ marginTop: 2 }}>{plannedText}</div>}
        {caps.note && <div style={{ marginTop: 2, opacity: 0.9 }}>{caps.note}</div>}
      </div>
    )
  }, [caps, implementedSignals.length, plannedSignals, signalGroups])

  return (
    <Card size="small" className="console-card console-signal-card" styles={{ body: { padding: 12 } }}>
      <Space align="center" style={{ width: '100%', justifyContent: 'space-between' }}>
        <Space size={6}>
          <ExperimentOutlined style={{ color: '#2563eb' }} />
          <Text strong>{mode === 'static' ? '静态定位模拟' : '路径运动模拟'}</Text>
        </Space>
        <Tooltip title={capabilitiesTooltip}>
          <Tag
            color={signalImplemented || !caps ? 'blue' : 'orange'}
            style={{ marginInlineEnd: 0, cursor: 'help' }}
          >
            {signal}
          </Tag>
        </Tooltip>
      </Space>

      <div className="constellation-picker">
        {signalGroups.map((g) => {
          const active = g.system === activeSystem
          const current = active ? signal.slice(g.system.length + 1) : ''
          return (
            <button
              key={g.system}
              type="button"
              className={`constellation-tile ${active ? 'active' : ''}`}
              onClick={() => {
                if (!active && g.signals[0]) {
                  onChangeSignal(`${g.system} ${g.signals[0].signal}`)
                }
              }}
              title={active ? signal : `切换到 ${g.label}`}
            >
              <span className="constellation-head">
                <span className={`signal-dot ${g.dot}`} />
                <span className="constellation-name">{g.label}</span>
              </span>
              <span className="constellation-signals">
                {active ? current : `${g.signals.length} 个信号`}
              </span>
            </button>
          )
        })}
      </div>

      <Select
        size="small"
        className="constellation-select"
        style={{ width: '100%', marginTop: 6 }}
        value={signal}
        onChange={onChangeSignal}
        options={(activeGroup?.signals ?? []).map((s) => {
          const key = `${s.system} ${s.signal}`
          const p = profiles[key]
          return {
            value: key,
            label: (
              <Space size={6}>
                <b>{s.signal}</b>
                <span className="constellation-option-meta mono-num">
                  {p ? `${fmtRateMsps(p.fs)} · ${p.gain} dB` : `${s.freq_mhz} MHz`}
                </span>
              </Space>
            ),
          }
        })}
      />

      <div className="signal-summary">
        <span className="mono-num">
          {fmtRateMsps(effFsUsed)} · {signalInfo?.freq_mhz ?? 1575.42} MHz ·{' '}
          {activeProfile?.modulation ?? signalInfo?.modulation ?? 'BPSK(1)'}
        </span>
        <Text type="secondary" className="mono-num" style={{ fontSize: 11.5 }}>
          {effLoop ? '持续发射' : `${effDuration} s`} · C/N0 {effCn0} dB-Hz · gain {effGain} dB ·
          衰减 {effAtten} dB
        </Text>
      </div>

      <div className="kv" style={{ marginTop: 4, alignItems: 'center' }}>
        <span>星历</span>
        <Button
          type="link"
          size="small"
          onClick={onOpenEphemeris}
          title={defaultEph ? `${defaultEph.filename}（点击管理星历）` : '点击前往星历库上传'}
          style={{
            padding: 0,
            height: 'auto',
            fontWeight: 600,
            maxWidth: 250,
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
            textAlign: 'right',
          }}
        >
          {defaultEph ? defaultEph.filename : '未上传 · 去上传'}
        </Button>
      </div>

      <Space style={{ width: '100%', justifyContent: 'space-between', marginTop: 4 }}>
        <Button
          size="small"
          type="link"
          style={{ paddingInline: 0 }}
          onClick={() => onApplyProfile(signal)}
          disabled={!activeProfile}
        >
          应用推荐参数
        </Button>
        <Space size={4}>
          <Button size="small" onClick={onOpenDefaults}>
            快速默认
          </Button>
          <Button size="small" icon={<SettingOutlined />} onClick={onOpenSettings}>
            设置
          </Button>
        </Space>
      </Space>

      {profileApplied && (
        <Text type="success" style={{ fontSize: 11.5, display: 'block', marginTop: 2 }}>
          已自动套用：{profileApplied}
        </Text>
      )}
    </Card>
  )
}
