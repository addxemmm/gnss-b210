import { useEffect, useMemo, useState } from 'react'
import { Badge, Button, Form, Tag, Tooltip, message } from 'antd'
import { ApiOutlined, ReloadOutlined, WarningOutlined } from '@ant-design/icons'
import { DEFAULT_PROVIDER, type MapProviderId } from '../lib/mapProviders'
import { useAppStore } from '../store/appStore'
import { saveQuickDefaults, setQuickGain, type QuickDefaults } from '../lib/api'
import { fmtRateMsps, QUICK_STATE_META } from '../lib/format'
import { buildQuickPayload } from '../lib/quickPayload'
import { describeSignalScope, isTxActive } from '../lib/signalScope'
import { scenarioById } from '../lib/presets'
import type { ParsedTrack } from '../lib/trackImport'
import { useConsoleResources } from '../hooks/useConsoleResources'
import { useQuickRunner } from '../hooks/useQuickRunner'
import { DEFAULT_POINT, useRoutePlan } from '../hooks/useRoutePlan'
import { useSimTime } from '../hooks/useSimTime'
import { useTxSettings } from '../hooks/useTxSettings'
import ConsoleMap, { type QueueSegment, type SceneMode } from '../components/console/ConsoleMap'
import SignalPickerCard from '../components/console/SignalPickerCard'
import ScenarioBar from '../components/console/ScenarioBar'
import ConsoleDetailTabs from '../components/console/ConsoleDetailTabs'
import LaunchDock from '../components/console/LaunchDock'
import ConsoleModals from '../components/console/ConsoleModals'
import LiveLogDrawer from '../components/console/LiveLogDrawer'

function outsideChina(lat: number, lon: number): boolean {
  return lon < 72.004 || lon > 137.8347 || lat < 0.8293 || lat > 55.8271
}

function useClock(active: boolean) {
  const [now, setNow] = useState(Date.now())
  useEffect(() => {
    if (!active) return
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [active])
  return now
}

export default function Console() {
  const setPage = useAppStore((s) => s.setPage)
  const pendingRoute = useAppStore((s) => s.pendingRoute)
  const setPendingRoute = useAppStore((s) => s.setPendingRoute)
  const [form] = Form.useForm<QuickDefaults>()

  const res = useConsoleResources()
  const route = useRoutePlan({ setRoutes: res.setRoutes })
  const [mode, setMode] = useState<SceneMode>('static')
  const [providerId, setProviderId] = useState<MapProviderId>(
    outsideChina(DEFAULT_POINT.lat, DEFAULT_POINT.lon) ? 'osm' : DEFAULT_PROVIDER.id,
  )
  const [detailTab, setDetailTab] = useState<'point' | 'time' | 'tune' | 'sky'>('point')
  const [defaultsOpen, setDefaultsOpen] = useState(false)
  const [logOpen, setLogOpen] = useState(false)
  const [scenarioId, setScenarioId] = useState<string | null>(null)
  const [txAfterGenerate, setTxAfterGenerate] = useState(true)

  const clock = useClock(true)
  const session = res.status?.session ?? null
  const sessionState = session?.state
  const running = isTxActive(sessionState)

  const tx = useTxSettings({
    status: res.status,
    caps: res.caps,
    deviceCap: res.deviceCap,
    autoSignalProfile: res.autoSignalProfile,
    running,
    session,
    shmFreeGb: res.status?.shm_free_gb,
    tzOffset: res.tzOffset,
  })
  const signalScope = describeSignalScope(session, tx.signal, mode)
  const simTime = useSimTime({
    status: res.status,
    startMode: tx.startMode,
    customStart: tx.customStart,
    tzOffset: res.tzOffset,
    clock,
  })
  const runner = useQuickRunner({
    status: res.status,
    setQuickStatus: res.setQuickStatus,
    refreshQuickStatus: res.refreshQuickStatus,
  })

  const txElapsed = useMemo(() => {
    if (typeof session?.tx_sent_s === 'number') return session.tx_sent_s
    if (sessionState === 'transmitting' && session?.tx_started_at) {
      return Math.max(0, (clock - new Date(session.tx_started_at).getTime()) / 1000)
    }
    return 0
  }, [session?.tx_sent_s, session?.tx_started_at, sessionState, clock])

  useEffect(() => {
    if (!pendingRoute) return
    setMode('route')
    route.loadRoute(pendingRoute)
    setPendingRoute(null)
  }, [pendingRoute, route.loadRoute, setPendingRoute])

  const changeSignal = (value: string) => {
    setScenarioId(null)
    tx.changeSignal(value)
  }

  const applyScenario = (id: string) => {
    const scenario = scenarioById(id)
    if (!scenario) return
    const shmFree = res.status?.shm_free_gb
    if (scenario.min_shm_gb && typeof shmFree === 'number' && shmFree < scenario.min_shm_gb) {
      message.warning(
        `「${scenario.label}」需要 /dev/shm ≥ ${scenario.min_shm_gb} GB，当前仅 ${shmFree.toFixed(1)} GB：请先停发清理后再试`,
      )
      return
    }
    setScenarioId(id)
    setMode(scenario.mode)
    tx.changeSignal(scenario.signal)
    tx.setFs(scenario.fs ?? null)
    tx.setDuration(scenario.duration_s ?? null)
    tx.setLoop(scenario.loop ?? true)
    tx.setQzssIgnoreHealth(Boolean(scenario.qzss_ignore_health))
    tx.setGalMaxSat(scenario.gal_max_sat ?? null)
    tx.setRouteHold(scenario.route_hold_s ?? null)
    tx.setGain(scenario.gain ?? null)
    tx.setOutageRaw(scenario.outage ?? '')
    route.setClimbM(scenario.climb_m ?? null)
    route.setPreset(scenario.preset ?? 'car_city')
    route.setMotionSpeed(scenario.speed_mps ?? null)
    route.setStopAtEnd(scenario.stop_at_end_s ?? null)
    route.setQueue([])
    if (scenario.mode === 'static') {
      route.setStaticPoint({ ...scenario.point })
      route.setWaypoints([])
      route.setPlan(null)
    } else {
      const pts = (scenario.waypoints ?? []).map((p) => ({ lat: p.lat, lon: p.lon }))
      route.setWaypoints(pts)
      route.setPlan(null)
      if (pts.length >= 2) void route.planRoute(pts)
    }
    message.success(`已套用「${scenario.label}」模板`)
  }

  const importTrack = (track: ParsedTrack) => {
    const last = track.points[track.points.length - 1]
    const segment: QueueSegment = {
      id: `import_${Date.now()}`,
      geometry: { type: 'LineString', coordinates: track.coordinates },
      distance_m: track.distanceM,
      duration_s: 0,
      start: { lat: track.start.lat, lon: track.start.lon, alt: track.start.alt },
      end: { lat: last.lat, lon: last.lon, alt: last.alt },
    }
    setScenarioId(null)
    setMode('route')
    route.setStaticPoint({ ...track.start })
    route.setWaypoints([])
    route.setPlan(null)
    route.setQueue([segment])
  }

  const useTokyoCoords = () => {
    route.setStaticPoint({ lat: 35.6762, lon: 139.6503, alt: 40 })
    route.setWaypoints([])
    route.setPlan(null)
    setMode('static')
    message.success('已切换到东京 (35.6762, 139.6503, 40 m)')
  }

  const startSim = async (overridePoint?: { lat: number; lon: number; alt?: number }) => {
    if (tx.capIssues.length) {
      message.warning(tx.capIssues[0])
      return
    }
    if (tx.parsedOutages.error) {
      message.warning(tx.parsedOutages.error)
      return
    }
    if (tx.impairmentError) {
      message.warning(tx.impairmentError)
      return
    }
    const payloadMode: SceneMode = overridePoint ? 'static' : mode
    if (payloadMode === 'route' && !route.hasRoute) {
      message.warning('路径模式至少需要两个点，或先加入一条路径队列')
      return
    }
    const first = route.combinedCoords[0]
    const target =
      payloadMode === 'route' && first
        ? { lat: first[1], lon: first[0], alt: route.point.alt }
        : overridePoint ?? route.point

    const payload = buildQuickPayload({
      mode: payloadMode,
      signal: tx.signal,
      txChannel: tx.txChannel,
      qzssIgnoreHealth: tx.qzssIgnoreHealth,
      outages: tx.parsedOutages.windows,
      lat: target.lat,
      lon: target.lon,
      alt: target.alt ?? route.point.alt ?? 10,
      preset: route.preset,
      motionSpeed: route.motionSpeed,
      motionAccel: route.motionAccel,
      motionDecel: route.motionDecel,
      stopAtEnd: route.stopAtEnd,
      durationS: tx.effDuration,
      fs: tx.effFsUsed,
      cn0: tx.effCn0,
      maxSat: tx.activeProfile?.max_sat ?? res.status?.defaults?.defaults.max_sat ?? 12,
      galMaxSat: tx.effGalMax,
      bdsMaxSat: tx.effBdsMax,
      routeHold: tx.effRouteHold,
      climbM: route.climbM,
      start: tx.startMode === 'now' ? undefined : simTime.startIso || undefined,
      gain: tx.effGain,
      atten: tx.effAtten,
      ionoModel: tx.ionoModel,
      tropoModel: tx.tropoModel,
      elevCn0Model: tx.elevCn0Model,
      maskSectors: tx.maskSectors,
      multipath: tx.multipath,
      jammers: tx.jammers,
      tx: txAfterGenerate,
      loop: tx.effLoop,
      geometry: payloadMode === 'route' ? route.combinedGeometry : null,
      segments: payloadMode === 'route' ? route.segmentPayload : [],
    })
    await runner.start(payload, tx.effDuration)
  }

  const applyOnlineGain = async (gain: number) => {
    const session = res.status?.session
    if (!session) {
      message.warning('当前没有发射会话，先启动任务')
      return
    }
    try {
      const out = await setQuickGain(gain, session.id)
      message.success(`在线增益已下发：${out.gain} dB（不中断发射）`)
      void res.refreshQuickStatus()
    } catch (e) {
      message.error(String(e))
    }
  }

  const openDefaults = () => {
    if (!res.status?.defaults) return
    form.setFieldsValue(res.status.defaults.defaults)
    setDefaultsOpen(true)
  }

  const saveDefaults = async () => {
    const values = await form.validateFields()
    try {
      const resolved = await saveQuickDefaults(values)
      if (res.status) res.setQuickStatus({ ...res.status, defaults: resolved })
      setDefaultsOpen(false)
      message.success('默认参数已保存，后续任务直接复用')
    } catch (e) {
      message.error(String(e))
    }
  }

  const device = res.status?.device
  const st = sessionState
    ? (QUICK_STATE_META[sessionState] ?? QUICK_STATE_META.idle)
    : QUICK_STATE_META.idle

  return (
    <div className="console">
      <div className="console-main">
        <div className="console-statusbar">
          <Badge
            status={
              running
                ? 'processing'
                : sessionState === 'failed'
                  ? 'error'
                  : sessionState === 'done'
                    ? 'success'
                    : 'default'
            }
            text={<span className="status-label">{signalScope.label}</span>}
          />
          <Tag color="blue" className="mono-num">
            {fmtRateMsps(tx.effFsUsed)} · CH{tx.txChannel}
          </Tag>
          <Tag color={tx.linkMode === 'shield_box' ? 'volcano' : 'default'} className="mono-num">
            {tx.linkMode === 'shield_box' ? '屏蔽箱链路' : '近场 45 dB'}
          </Tag>
          <Tooltip title="点击管理广播星历">
            <Tag
              icon={<ApiOutlined />}
              color={simTime.defaultEph ? 'cyan' : 'warning'}
              style={{ cursor: 'pointer' }}
              onClick={() => setPage('ephemeris')}
            >
              星历：{simTime.defaultEph ? simTime.defaultEph.filename : '未上传'}
            </Tag>
          </Tooltip>
          <Tag icon={<WarningOutlined />} color={device?.gpsdo ? 'green' : 'gold'}>
            {device?.gpsdo ? '外部 10 MHz/PPS' : '无 GPSDO（短测可用）'}
          </Tag>
          <span style={{ flex: 1 }} />
          <Tag color={st.color}>{st.text}</Tag>
          <Tooltip title="刷新状态">
            <Button size="small" icon={<ReloadOutlined />} onClick={() => void res.refreshQuickStatus()} />
          </Tooltip>
        </div>

        <ScenarioBar activeId={scenarioId} disabled={running} onApply={applyScenario} />

        <ConsoleMap
          mode={mode}
          providerId={providerId}
          point={route.point}
          waypoints={route.waypoints}
          plan={route.plan}
          queue={route.queue}
          segmentsCount={route.segments.length}
          routeDistance={route.combinedDistance}
          routeDuration={route.routeDuration}
          planning={route.planning}
          effLoop={tx.effLoop}
          effDuration={tx.effDuration}
          liveActive={running && session?.mode === 'route' && route.hasRoute}
          liveTrack={route.motionTrack}
          liveElapsed={txElapsed}
          liveHold={tx.effRouteHold}
          onChangeMode={setMode}
          onChangeProvider={setProviderId}
          onSetStaticPoint={route.setStaticPoint}
          onAddWaypoint={route.addWaypoint}
          onSetWaypointsAndPlan={route.setWaypointsAndPlan}
          onClearCurrentRoute={route.clearCurrentRoute}
          onReplan={() => void route.planRoute(route.waypoints)}
          onStartStaticAt={(p) => void startSim(p)}
          onPickPlaceResult={(item) => {
            const p = { lat: item.lat, lon: item.lon }
            if (mode === 'static') route.setStaticPoint({ ...p, alt: route.point.alt })
            else {
              route.setWaypoints([p])
              route.setPlan(null)
            }
            message.success(`已定位：${item.label}`)
          }}
        />
      </div>

      <aside className="console-side">
        <SignalPickerCard
          mode={mode}
          signal={tx.signal}
          running={signalScope.active}
          runningSignal={signalScope.liveSignal}
          runningMode={signalScope.liveMode}
          lastSignal={signalScope.lastSignal}
          linkMode={tx.linkMode}
          caps={res.caps}
          profiles={tx.profiles}
          activeProfile={tx.activeProfile}
          signalInfo={tx.signalInfo}
          signalImplemented={tx.signalImplemented}
          effFsUsed={tx.effFsUsed}
          effDuration={tx.effDuration}
          effCn0={tx.effCn0}
          effGain={tx.effGain}
          effAtten={tx.effAtten}
          effLoop={tx.effLoop}
          defaultEph={simTime.defaultEph}
          profileApplied={tx.profileApplied}
          onChangeSignal={changeSignal}
          onSyncSignal={changeSignal}
          onApplyProfile={(sig) => tx.applyProfile(sig, true)}
          onOpenDefaults={openDefaults}
          onOpenSettings={() => setPage('settings')}
          onOpenEphemeris={() => setPage('ephemeris')}
        />

        <ConsoleDetailTabs
          mode={mode}
          detailTab={detailTab}
          onChangeTab={setDetailTab}
          tx={tx}
          route={route}
          simTime={simTime}
          presets={res.presets}
          deviceCap={res.deviceCap}
          driverInfo={res.driverInfo}
          tzOffset={res.tzOffset}
          status={res.status}
          running={running}
          session={res.status?.session ?? null}
          onApplyGain={applyOnlineGain}
          onUseTokyoCoords={useTokyoCoords}
          onOpenLoadRoute={route.openLoadRoute}
          onOpenSaveQueue={() => route.setSaveQueueOpen(true)}
          onImportTrack={importTrack}
        />

        <LaunchDock
          mode={mode}
          effLoop={tx.effLoop}
          txAfterGenerate={txAfterGenerate}
          effDuration={tx.effDuration}
          effRouteHold={tx.effRouteHold}
          routeDuration={route.routeDuration}
          hasRoute={route.hasRoute}
          startMode={tx.startMode}
          startIso={simTime.startIso}
          starting={runner.starting}
          session={session}
          tzOffset={res.tzOffset}
          clock={clock}
          notice={runner.notice}
          capabilityIssues={tx.capIssues}
          onChangeLoop={tx.setLoop}
          onChangeTxAfterGenerate={setTxAfterGenerate}
          onChangeDuration={tx.setDuration}
          onStart={() => void startSim()}
          onStop={() => void runner.stop()}
          onOpenLog={() => setLogOpen(true)}
        />
      </aside>

      <ConsoleModals
        defaultsOpen={defaultsOpen}
        onCloseDefaults={() => setDefaultsOpen(false)}
        form={form}
        defaults={res.status?.defaults}
        onSaveDefaults={() => void saveDefaults()}
        saveQueueOpen={route.saveQueueOpen}
        onCloseSaveQueue={() => route.setSaveQueueOpen(false)}
        queueName={route.queueName}
        onChangeQueueName={route.setQueueName}
        onSaveQueue={() => void route.saveQueue()}
        hasRoute={route.hasRoute}
        segmentsCount={route.segments.length}
        combinedDistance={route.combinedDistance}
        loadRouteOpen={route.loadRouteOpen}
        onCloseLoadRoute={() => route.setLoadRouteOpen(false)}
        routes={res.routes}
        onLoadRoute={route.loadRoute}
      />

      <LiveLogDrawer
        open={logOpen}
        onClose={() => setLogOpen(false)}
        sessionId={session?.id ?? null}
      />
    </div>
  )
}
