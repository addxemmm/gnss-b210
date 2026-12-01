import { useMemo } from 'react'
import { Button, Card, Space, Select, Tag, Tooltip, Typography } from 'antd'
import { ExperimentOutlined, SettingOutlined } from '@ant-design/icons'
import type { EphemerisMeta, GnssCapabilities, GnssSignal, SignalProfile } from '../../lib/api'
import { CONSTELLATION_META, fmtRateMsps } from '../../lib/format'
import { linkGainFor, type RfLinkMode } from '../../lib/linkMode'
import { signalReadiness } from '../../lib/signalReadiness'
import type { SceneMode } from './ConsoleMap'

const { Text } = Typography

export type SignalPickerCardProps = {
  mode: SceneMode
  signal: string
  /** A session is on the air right now. */
  running?: boolean
  /** Signal actually being transmitted, when `running`. */
  runningSignal?: string | null
  runningMode?: SceneMode | null
  /** Signal of the last finished session (undefined/null when none). */
  lastSignal?: string | null
  linkMode: RfLinkMode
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
  onSyncSignal?: (sig: string) => void
  onApplyProfile: (sig: string) => void
  onOpenDefaults: () => void
  onOpenSettings: () => void
  onOpenEphemeris: () => void
}

export default function SignalPickerCard({
  mode,
  signal,
  running = false,
  runningSignal = null,
  lastSignal = null,
  linkMode,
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
  onSyncSignal,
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
  // Tiles pick the constellation; the select below must only offer that
  // constellation's signals (never the full cross-system list).
  const activeGroup = signalGroups.find((g) => g.system === activeSystem) ?? null
  const liveSystem = useMemo(
    () =>
      implementedSignals.find((s) => `${s.system} ${s.signal}` === runningSignal)?.system ?? null,
    [implementedSignals, runningSignal],
  )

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
        {running ? (
          <Tag color="success" className="signal-live-tag">
            <span className="live-dot" />
            {runningSignal ?? signal}
          </Tag>
        ) : (
          <Tooltip title={capabilitiesTooltip}>
            <Tag
              color={signalImplemented || !caps ? 'blue' : 'orange'}
              style={{ marginInlineEnd: 0, cursor: 'help' }}
            >
              {signal}
            </Tag>
          </Tooltip>
        )}
      </Space>

      {running ? (
        <div className="signal-scope-hint live">
          <span className="scope-live">
            <span className="live-dot" />
            正在发射
          </span>
          <span className="scope-signal mono-num">{runningSignal ?? signal}</span>
          <span className="scope-note">下方为下次发射配置</span>
        </div>
      ) : lastSignal && lastSignal !== signal ? (
        <div className="signal-scope-hint">
          <span>
            最近任务 <b className="mono-num">{lastSignal}</b>
          </span>
          <Button
            type="link"
            size="small"
            className="scope-link"
            onClick={() => onSyncSignal?.(lastSignal)}
          >
            载入该信号
          </Button>
        </div>
      ) : null}

      <div className="constellation-picker">
        {signalGroups.map((g) => {
          const active = g.system === activeSystem
          const live = running && liveSystem === g.system
          const current = active ? signal.slice(g.system.length + 1) : ''
          return (
            <button
              key={g.system}
              type="button"
              aria-pressed={active}
              className={`constellation-tile ${active ? 'active' : ''} ${live ? 'live' : ''}`}
              onClick={() => {
                if (!active && g.signals[0]) {
                  onChangeSignal(`${g.system} ${g.signals[0].signal}`)
                }
              }}
              title={active ? signal : `切换到 ${g.label}`}
            >
              {live && <span className="tile-live-badge">发射中</span>}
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
        showSearch
        filterOption={(input, option) =>
          String((option as { value?: unknown } | undefined)?.value ?? '')
            .toLowerCase()
            .includes(input.trim().toLowerCase())
        }
        options={(activeGroup?.signals ?? []).map((s) => {
          const key = `${s.system} ${s.signal}`
          const p = profiles[key]
          const ready = signalReadiness(key)
          return {
            value: key,
            label: (
              <Space size={6}>
                <b>{s.signal}</b>
                <span className="constellation-option-meta mono-num">
                  {p
                    ? `${fmtRateMsps(p.fs)} · ${linkGainFor(linkMode, key)} dB`
                    : `${s.freq_mhz} MHz`}
                </span>
                <Tag
                  color={ready.color}
                  title={ready.title}
                  className="signal-ready-tag"
                >
                  {ready.label}
                </Tag>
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
