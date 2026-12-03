import { Alert, Button, Card, Col, Progress, Row, Segmented, Space, Switch, Tag, Tooltip, Typography } from 'antd'
import { CodeOutlined, PauseCircleOutlined, PlayCircleFilled } from '@ant-design/icons'
import type { QuickSession } from '../../lib/api'
import { fmtOffset, fmtOffsetLabel, QUICK_STATE_META } from '../../lib/format'
import { underflowTone } from '../../lib/telemetry'
import type { SceneMode } from './ConsoleMap'

const { Text } = Typography

const DURATIONS = [30, 60, 90, 180, 300]

export type LaunchDockProps = {
  mode: SceneMode
  effLoop: boolean
  txAfterGenerate: boolean
  effDuration: number
  effRouteHold: number
  routeDuration: number | null
  hasRoute: boolean
  startMode: 'now' | 'ephemeris' | 'custom'
  startIso: string
  starting: boolean
  session: QuickSession | null
  tzOffset: number
  clock: number
  notice: string | null
  capabilityIssues?: string[]
  onChangeLoop: (v: boolean) => void
  onChangeTxAfterGenerate: (v: boolean) => void
  onChangeDuration: (d: number) => void
  onStart: () => void
  onStop: () => void
  onOpenLog: () => void
}

export default function LaunchDock({
  mode,
  effLoop,
  txAfterGenerate,
  effDuration,
  effRouteHold,
  routeDuration,
  hasRoute,
  startMode,
  startIso,
  starting,
  session,
  tzOffset,
  clock,
  notice,
  capabilityIssues,
  onChangeLoop,
  onChangeTxAfterGenerate,
  onChangeDuration,
  onStart,
  onStop,
  onOpenLog,
}: LaunchDockProps) {
  const sessionState = session?.state
  const running = ['queued', 'generating', 'starting_tx', 'transmitting'].includes(
    sessionState ?? '',
  )
  const st = sessionState ? (QUICK_STATE_META[sessionState] ?? QUICK_STATE_META.idle) : QUICK_STATE_META.idle
  const progressPct = Math.round((session?.progress ?? 0) * 100)
  const txElapsed =
    session?.tx_sent_s ??
    (sessionState === 'transmitting' && session?.tx_started_at
      ? Math.max(0, (clock - new Date(session.tx_started_at).getTime()) / 1000)
      : 0)
  const txDuration = session?.tx_duration_s ?? effDuration
  const txPct = Math.min(100, Math.round((txElapsed / Math.max(1, txDuration)) * 100))
  const genStart = session?.generated_started_at
    ? new Date(session.generated_started_at).getTime()
    : null
  const genEnd = session?.generated_ended_at
    ? new Date(session.generated_ended_at).getTime()
    : clock
  const genElapsed = genStart ? Math.max(0, (genEnd - genStart) / 1000) : 0
  const prebufferElapsed =
    genStart && session?.tx_started_at
      ? Math.max(0, (new Date(session.tx_started_at).getTime() - genStart) / 1000)
      : genElapsed
  const isLive = !!session?.live
  const uf = session?.underflows
  const ufTone = underflowTone(uf)
  const disabledReason =
    capabilityIssues?.length
      ? capabilityIssues[0]
      : mode === 'route' && !hasRoute
        ? '路径模式至少需要两个点，或先加入一条路径队列'
        : startMode === 'custom' && !startIso
          ? '自定义起始时间无效'
          : null

  return (
    <Card size="small" className="console-card console-launch console-dock" styles={{ body: { padding: 12 } }}>
      <Space direction="vertical" size={8} style={{ width: '100%' }}>
        <Row gutter={8} align="middle" wrap={false}>
          <Col flex="auto">
            <Space size={6}>
              <Tooltip
                title={
                  effLoop
                    ? mode === 'route' && routeDuration
                      ? `路线开始先原地保持约 ${Math.round(effRouteHold)} s（便于手机冷启动锁定），随后运动约 ${Math.round(routeDuration)} s；到终点后原地保持，继续发射，直到点「停止」。`
                      : '每 180 s 流式生成一段并接续发射，GPS 时间连续；点「停止」结束。'
                    : '关闭后按设定的发射时长生成并发射一次。'
                }
              >
                <Text strong style={{ cursor: 'help' }}>
                  持续发射
                </Text>
              </Tooltip>
              <Tag color={effLoop ? 'green' : 'default'} style={{ marginInlineEnd: 0 }}>
                {effLoop ? '直到停止' : '定时'}
              </Tag>
            </Space>
          </Col>
          <Col>
            <Switch checked={effLoop} onChange={onChangeLoop} size="small" />
          </Col>
          <Col>
            <Text type="secondary" style={{ fontSize: 12 }}>
              立即发射
            </Text>
          </Col>
          <Col>
            <Switch checked={txAfterGenerate} onChange={onChangeTxAfterGenerate} size="small" />
          </Col>
        </Row>

        {!effLoop && (
          <Space style={{ width: '100%', justifyContent: 'space-between' }} size={6}>
            <Text type="secondary" style={{ fontSize: 12, whiteSpace: 'nowrap' }}>
              时长
            </Text>
            <Segmented
              block
              size="small"
              style={{ flex: 1 }}
              value={effDuration}
              onChange={(v) => onChangeDuration(Number(v))}
              options={DURATIONS.map((d) => ({ label: `${d}s`, value: d }))}
            />
          </Space>
        )}

        {!effLoop && mode === 'route' && routeDuration ? (
          <Space style={{ width: '100%', justifyContent: 'space-between' }}>
            <Text type="secondary" style={{ fontSize: 11.5 }}>
              按路线/运动方式约需 <span className="mono-num">{Math.round(routeDuration)} s</span>
            </Text>
            <Button
              size="small"
              onClick={() =>
                onChangeDuration(Math.min(600, Math.max(10, Math.ceil(routeDuration / 10) * 10)))
              }
            >
              设为路线时长
            </Button>
          </Space>
        ) : null}

        {session?.stream_storage === 'disk' ? (
          <Alert
            type="warning"
            showIcon
            message="持续流已回落到磁盘 tmp/（未使用 /dev/shm），可能引发 underflow"
            description="检查 /dev/shm 剩余空间或降低采样率；本次结果不建议作为零 underflow 证据。"
          />
        ) : null}

        {running ? (
          <>
            <div className="launch-state">
              <Space>
                {sessionState === 'transmitting' && <span className="live-dot" />}
                <Text strong>{st.text}</Text>
                {session?.signal ? (
                  <Tag color="green" style={{ marginInlineEnd: 0 }}>
                    {session.signal}
                  </Tag>
                ) : null}
                {sessionState === 'transmitting' ? (
                  <Tooltip title="UHD TX underflow 计数（来自 tx.log 实时解析）">
                    <Tag
                      className="uf-badge mono-num"
                      color={ufTone === 'ok' ? 'green' : ufTone === 'warn' ? 'red' : 'default'}
                      style={{ marginInlineEnd: 0 }}
                    >
                      UF: {ufTone === 'none' ? '—' : uf}
                    </Tag>
                  </Tooltip>
                ) : null}
                {sessionState === 'transmitting' && session?.source_stalls !== undefined ? (
                  <Tooltip title="取数等待 >10 ms 的次数（0 = 环形缓冲从未饿死）">
                    <Tag
                      className="mono-num"
                      color={session.source_stalls === 0 ? 'green' : 'orange'}
                      style={{ marginInlineEnd: 0 }}
                    >
                      STALL: {session.source_stalls}
                    </Tag>
                  </Tooltip>
                ) : null}
                {isLive && session?.stream_storage === 'shm' ? (
                  <Tag color="green" style={{ marginInlineEnd: 0 }}>
                    SHM tmpfs
                  </Tag>
                ) : null}
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {session?.message}
                </Text>
              </Space>
            </div>
            {sessionState === 'transmitting' ? (
              isLive ? (
                <>
                  <Progress percent={100} showInfo={false} status="active" strokeColor="#52c41a" />
                  <Text type="secondary" className="mono-num" style={{ fontSize: 11.5 }}>
                    持续发射 {txElapsed.toFixed(1)} s · 已生成 {session?.chunks_generated ?? 0} 段
                    {session?.tx_channel != null ? ` · CH${session.tx_channel}` : ''}
                    {session?.tx_rate_msps != null
                      ? ` · TX ${session.tx_rate_msps.toFixed(3)} Msps`
                      : ''}
                    {session?.sim_start
                      ? ` · 仿真 ${fmtOffset(session.sim_start, tzOffset)} ${fmtOffsetLabel(tzOffset)}`
                      : ''}
                    {session?.cn0 != null ? ` · C/N0 ${session.cn0}` : ''}
                    {session?.gain != null ? ` · gain ${session.gain} dB` : ''}
                    {session?.atten_db != null ? ` · 衰减 ${session.atten_db} dB` : ''}
                    {prebufferElapsed > 0 ? ` · 首段预生成 ${prebufferElapsed.toFixed(0)} s` : ''}
                  </Text>
                </>
              ) : (
                <>
                  <Progress percent={txPct} status="active" strokeColor="#52c41a" />
                  <Text type="secondary" className="mono-num" style={{ fontSize: 11.5 }}>
                    已发射 {txElapsed.toFixed(1)} s / {txDuration} s
                    {session?.tx_channel != null ? ` · CH${session.tx_channel}` : ''}
                    {genElapsed > 0 ? ` · 生成用时 ${genElapsed.toFixed(0)} s` : ''}
                  </Text>
                </>
              )
            ) : (
              <>
                <Progress percent={progressPct} status="active" />
                <Text type="secondary" className="mono-num" style={{ fontSize: 11.5 }}>
                  生成 IQ{genElapsed > 0 ? ` · 已用 ${genElapsed.toFixed(0)} s` : ''}
                  （生成完成后才开始发射）
                </Text>
              </>
            )}
            <Space style={{ width: '100%' }}>
              <Button
                danger
                icon={<PauseCircleOutlined />}
                onClick={onStop}
                style={{ flex: 1 }}
              >
                停止
              </Button>
              <Button icon={<CodeOutlined />} onClick={onOpenLog}>
                实时日志
              </Button>
            </Space>
          </>
        ) : (
          <Row gutter={8} wrap={false}>
            <Col flex="auto">
              <Tooltip title={disabledReason ?? ''}>
                <span className="launch-btn-wrap">
                  <Button
                    block
                    type="primary"
                    size="large"
                    className="launch-btn"
                    icon={<PlayCircleFilled />}
                    loading={starting}
                    onClick={onStart}
                    disabled={Boolean(disabledReason)}
                  >
                    {effLoop ? '开始持续模拟' : '开始模拟'}
                  </Button>
                </span>
              </Tooltip>
            </Col>
            <Col flex="none">
              <Tooltip title="查看快速模拟实时日志">
                <Button
                  size="large"
                  icon={<CodeOutlined />}
                  onClick={onOpenLog}
                  style={{ height: 46, borderRadius: 10 }}
                >
                  实时日志
                </Button>
              </Tooltip>
            </Col>
          </Row>
        )}

        {session &&
          !running &&
          (sessionState === 'done' ||
            sessionState === 'ready' ||
            sessionState === 'failed' ||
            sessionState === 'stopped') && (
            <div className={`last-result ${sessionState}`}>
              <Space direction="vertical" size={2} style={{ width: '100%' }}>
                <Space style={{ justifyContent: 'space-between', width: '100%' }}>
                  <Text strong>{session.message}</Text>
                  <Tag color={st.color}>{st.text}</Tag>
                </Space>
                <Text type="secondary" className="mono-num" style={{ fontSize: 11.5 }}>
                  {session.live
                    ? `持续任务 · 共 ${session.chunks_generated ?? 0} 段`
                    : `任务 ${session.job_id}`}{' '}
                  · 模式 {session.mode === 'static' ? '静态定位' : '路径运动'}
                  {session.signal ? ` · ${session.signal}` : ''}
                  {session.artifacts?.length ? ` · ${session.artifacts.length} 个产物` : ''}
                  {!session.live && genElapsed > 0 ? ` · 生成 ${genElapsed.toFixed(0)} s` : ''}
                </Text>
                {session.job_error && <Text type="danger">{session.job_error}</Text>}
              </Space>
            </div>
          )}

        {notice && <Text type="warning">{notice}</Text>}
      </Space>
    </Card>
  )
}
