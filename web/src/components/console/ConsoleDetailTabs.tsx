import { Card, Space, Tabs } from 'antd'
import {
  AimOutlined,
  ClockCircleOutlined,
  EnvironmentOutlined,
  NodeIndexOutlined,
  SlidersOutlined,
} from '@ant-design/icons'
import type { MotionPreset, QuickStatus, SdrDriverSpec } from '../../lib/api'
import type { DriverInfo } from '../../hooks/useConsoleResources'
import type { ParsedTrack } from '../../lib/trackImport'
import { DEFAULT_POINT } from '../../hooks/useRoutePlan'
import type { RoutePlanApi } from '../../hooks/useRoutePlan'
import type { SimTimeApi } from '../../hooks/useSimTime'
import type { TxSettingsApi } from '../../hooks/useTxSettings'
import type { SceneMode } from './ConsoleMap'
import RoutePanel from './RoutePanel'
import TimePanel from './TimePanel'
import RfTunePanel from './RfTunePanel'
import SkyplotCard from './SkyplotCard'
import { WIDEBAND, isWidebandSignal } from '../../lib/deviceCapabilities'

export type ConsoleDetailTabsProps = {
  mode: SceneMode
  detailTab: 'point' | 'time' | 'tune' | 'sky'
  onChangeTab: (key: 'point' | 'time' | 'tune' | 'sky') => void
  tx: TxSettingsApi
  route: RoutePlanApi
  simTime: SimTimeApi
  presets: MotionPreset[]
  deviceCap: SdrDriverSpec | null
  driverInfo: DriverInfo
  tzOffset: number
  status: QuickStatus | null
  running?: boolean
  session?: import('../../lib/api').QuickSession | null
  onApplyGain?: (gain: number) => void
  onUseTokyoCoords: () => void
  onOpenLoadRoute: () => void
  onOpenSaveQueue: () => void
  onImportTrack: (track: ParsedTrack, fileName: string) => void
}

/** Right-hand parameter tabs: point/motion, simulation time, RF tuning. */
export default function ConsoleDetailTabs({
  mode,
  detailTab,
  onChangeTab,
  tx,
  route,
  simTime,
  presets,
  deviceCap,
  driverInfo,
  tzOffset,
  status,
  running = false,
  session = null,
  onApplyGain,
  onUseTokyoCoords,
  onOpenLoadRoute,
  onOpenSaveQueue,
  onImportTrack,
}: ConsoleDetailTabsProps) {
  return (
    <Card
      size="small"
      className="console-card side-tabs-card"
      styles={{ body: { padding: '2px 12px 8px' } }}
    >
      <Tabs
        size="small"
        activeKey={detailTab}
        onChange={(k) => onChangeTab(k as 'point' | 'time' | 'tune' | 'sky')}
        items={[
          {
            key: 'point',
            label: (
              <Space size={4}>
                {mode === 'static' ? <EnvironmentOutlined /> : <NodeIndexOutlined />}
                <span>{mode === 'static' ? '定位点' : '运动'}</span>
              </Space>
            ),
            children: (
              <RoutePanel
                mode={mode}
                point={route.point}
                defaultPoint={DEFAULT_POINT}
                presets={presets}
                preset={route.preset}
                motionSpeed={route.motionSpeed}
                motionAccel={route.motionAccel}
                motionDecel={route.motionDecel}
                stopAtEnd={route.stopAtEnd}
                climbM={route.climbM}
                routeDistance={route.combinedDistance}
                routeDuration={route.routeDuration}
                queue={route.queue}
                currentSegment={route.currentSegment}
                segmentsCount={route.segments.length}
                waypoints={route.waypoints}
                hasRoute={route.hasRoute}
                onChangeStaticPoint={route.setStaticPoint}
                onChangePreset={route.setPreset}
                onChangeMotionSpeed={route.setMotionSpeed}
                onChangeMotionAccel={route.setMotionAccel}
                onChangeMotionDecel={route.setMotionDecel}
                onChangeStopAtEnd={route.setStopAtEnd}
                onChangeClimb={route.setClimbM}
                onResetMotionOverrides={route.resetMotion}
                onAddCurrentToQueue={route.addCurrentToQueue}
                onMoveQueueSegment={route.moveQueueSegment}
                onRemoveQueueSegment={route.removeQueueSegment}
                onUpdateQueueSegment={route.updateQueueSegment}
                onClearQueue={route.clearQueue}
                onRemoveWaypoint={route.removeWaypoint}
                onOpenLoadRoute={onOpenLoadRoute}
                onOpenSaveQueue={onOpenSaveQueue}
                onImportTrack={onImportTrack}
              />
            ),
          },
          {
            key: 'time',
            label: (
              <Space size={4}>
                <ClockCircleOutlined />
                <span>仿真时间</span>
              </Space>
            ),
            children: (
              <TimePanel
                startMode={tx.startMode}
                customStart={tx.customStart}
                startIso={simTime.startIso}
                ephMid={simTime.ephMid}
                timeScales={simTime.timeScales}
                tzOffset={tzOffset}
                defaultEph={simTime.defaultEph}
                startWithinEph={simTime.startWithinEph}
                onChangeStartMode={tx.setStartMode}
                onChangeCustomStart={tx.setCustomStart}
              />
            ),
          },
          {
            key: 'tune',
            label: (
              <Space size={4}>
                <SlidersOutlined />
                <span>微调</span>
              </Space>
            ),
            children: (
              <RfTunePanel
                signal={tx.signal}
                effCn0={tx.effCn0}
                effGain={tx.effGain}
                effAtten={tx.effAtten}
                txChannel={tx.txChannel}
                qzssIgnoreHealth={tx.qzssIgnoreHealth}
                outageRaw={tx.outageRaw}
                outageError={tx.parsedOutages.error}
                hasActiveProfile={Boolean(tx.activeProfile)}
                warnings={status?.warnings}
                rfWarnings={tx.rfWarnings}
                gainMin={deviceCap?.gain_min_db ?? 0}
                gainMax={deviceCap?.gain_max_db ?? 89.75}
                txChannels={deviceCap?.tx_channels ?? 2}
                capabilityIssues={tx.capIssues}
                driverName={driverInfo.name}
                plannedDrivers={driverInfo.planned}
                linkMode={tx.linkMode}
                running={running}
                onlineGain={session?.gain_online ?? session?.gain}
                onApplyGain={onApplyGain}
                onChangeCn0={tx.setCn0}
                onChangeGain={tx.setGain}
                onChangeAtten={tx.setAtten}
                onChangeTxChannel={tx.setTxChannel}
                onChangeQzssIgnoreHealth={tx.setQzssIgnoreHealth}
                onChangeOutageRaw={tx.setOutageRaw}
                onChangeLinkMode={tx.setLinkMode}
                onUseTokyoCoords={onUseTokyoCoords}
                onResetProfile={() => tx.applyProfile(tx.signal, true)}
                ionoModel={tx.ionoModel}
                tropoModel={tx.tropoModel}
                impairments={tx.impairments}
                onChangeIonoModel={tx.setIonoModel}
                onChangeTropoModel={tx.setTropoModel}
              />
            ),
          },
          {
            key: 'sky',
            label: (
              <Space size={4}>
                <AimOutlined />
                <span>星空/频谱</span>
              </Space>
            ),
            children: (
              <SkyplotCard
                signal={tx.signal}
                freqHz={tx.signalFreqHz}
                fsHz={tx.effFsUsed}
                mcrHz={isWidebandSignal(tx.signal) ? WIDEBAND.mcrHz : null}
                ionoModel={tx.ionoModel}
                tropoModel={tx.tropoModel}
                sessionId={session?.id ?? null}
                running={running}
              />
            ),
          },
        ]}
      />
    </Card>
  )
}
