import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { message } from 'antd'
import type {
  ElevCn0Model,
  GnssCapabilities,
  GnssSignal,
  IonoModel,
  QuickSession,
  QuickStatus,
  SdrDriverSpec,
  SignalProfile,
  TropoModel,
} from '../lib/api'
import { activeImpairmentCount, firstImpairmentError } from '../lib/impairments'
import { capabilityIssues, parseOutageWindows, widebandChecks } from '../lib/deviceCapabilities'
import { toLocalInput } from '../lib/format'
import {
  linkGainFor,
  readRfLinkMode,
  writeRfLinkMode,
  type RfLinkMode,
} from '../lib/linkMode'
import { isTxActive } from '../lib/signalScope'

const FALLBACK_SIGNAL = 'GPS L1 C/A'

export type TxSettingsArgs = {
  status: QuickStatus | null
  caps: GnssCapabilities | null
  deviceCap: SdrDriverSpec | null
  autoSignalProfile: boolean
  running: boolean
  session: QuickSession | null
  shmFreeGb?: number | null
  tzOffset: number
}

/**
 * Signal selection, RF parameters and the persisted link-mode gain policy.
 * Keeping this out of the page makes the "what transmits next" state testable
 * and stops profile switching from silently resetting a shielded bench to 45 dB.
 */
export function useTxSettings({
  status,
  caps,
  deviceCap,
  autoSignalProfile,
  running,
  session,
  shmFreeGb,
  tzOffset,
}: TxSettingsArgs) {
  const [signal, setSignal] = useState(FALLBACK_SIGNAL)
  const [duration, setDuration] = useState<number | null>(null)
  const [loop, setLoop] = useState<boolean | null>(null)
  const [cn0, setCn0] = useState<number | null>(null)
  const [gain, setGain] = useState<number | null>(null)
  const [atten, setAtten] = useState<number | null>(null)
  const [fs, setFs] = useState<number | null>(null)
  const [galMaxSat, setGalMaxSat] = useState<number | null>(null)
  const [bdsMaxSat, setBdsMaxSat] = useState<number | null>(null)
  const [routeHold, setRouteHold] = useState<number | null>(null)
  const [txChannel, setTxChannel] = useState<0 | 1>(0)
  const [qzssIgnoreHealth, setQzssIgnoreHealth] = useState(false)
  const [ionoModel, setIonoModelState] = useState<IonoModel>('off')
  const [tropoModel, setTropoModelState] = useState<TropoModel>('off')
  const [elevCn0Model, setElevCn0Model] = useState<ElevCn0Model>('off')
  const [maskSectors, setMaskSectors] = useState<string[]>([])
  const [multipath, setMultipath] = useState('')
  const [jammers, setJammers] = useState<string[]>([])
  const [outageRaw, setOutageRaw] = useState('')
  const [profileApplied, setProfileApplied] = useState<string | null>(null)
  const [linkMode, setLinkModeState] = useState<RfLinkMode>(() => readRfLinkMode())

  const signalRef = useRef(signal)
  const linkModeRef = useRef(linkMode)
  const lastProfileSignal = useRef('')
  const syncedSession = useRef<string | null>(null)
  const startInitialized = useRef(false)

  const [startMode, setStartMode] = useState<'now' | 'ephemeris' | 'custom'>('now')
  const [customStart, setCustomStart] = useState('')

  useEffect(() => {
    signalRef.current = signal
    linkModeRef.current = linkMode
  }, [signal, linkMode])

  const defaults = status?.defaults
  const profiles = defaults?.signal_profiles ?? {}
  const activeProfile: SignalProfile | undefined = profiles[signal]

  const signalInfo = useMemo(
    () => (caps?.signals ?? []).find((s) => `${s.system} ${s.signal}` === signal),
    [caps, signal],
  )
  const signalImplemented = useMemo(
    () => Boolean(signalInfo && signalInfo.status === 'implemented'),
    [signalInfo],
  )

  // The physical chain owns the default gain; the slider is the only override.
  const effGain = gain ?? linkGainFor(linkMode, signal)
  const effDuration = duration ?? activeProfile?.duration_s ?? defaults?.defaults.duration_s ?? 90
  const effCn0 = cn0 ?? activeProfile?.cn0 ?? defaults?.defaults.cn0 ?? 45
  const effAtten = atten ?? activeProfile?.atten_db ?? defaults?.defaults.atten_db ?? 0
  const effLoop = loop ?? activeProfile?.loop ?? defaults?.defaults.loop ?? true
  const effFs = fs ?? activeProfile?.fs ?? defaults?.defaults.fs ?? 2_500_000
  const effGalMax = galMaxSat ?? activeProfile?.gal_max_sat ?? defaults?.defaults.gal_max_sat ?? 8
  const effBdsMax = bdsMaxSat ?? activeProfile?.bds_max_sat ?? defaults?.defaults.bds_max_sat ?? 10
  const effRouteHold = routeHold ?? activeProfile?.route_hold_s ?? defaults?.defaults.route_hold_s ?? 120

  const effFsUsed = Math.max(effFs, (signalInfo?.min_fs_msps ?? 0) * 1e6)
  const signalFreqHz = (signalInfo?.freq_mhz ?? 0) * 1e6 || defaults?.defaults.freq || 0

  const wideband = useMemo(
    () =>
      widebandChecks({
        signal,
        fsHz: effFsUsed,
        shmFreeGb,
        cap: deviceCap,
      }),
    [signal, effFsUsed, shmFreeGb, deviceCap],
  )

  const capIssues = useMemo(() => {
    const generic =
      deviceCap && signalFreqHz > 0
        ? capabilityIssues({
            freqHz: signalFreqHz,
            fsHz: effFsUsed,
            gainDb: effGain,
            txChannel,
            cap: deviceCap,
          })
        : []
    return [...generic, ...wideband.blockers]
  }, [deviceCap, signalFreqHz, effFsUsed, effGain, txChannel, wideband.blockers])

  const parsedOutages = useMemo(() => parseOutageWindows(outageRaw), [outageRaw])

  const impairments = useMemo(
    () => ({
      elevCn0Model,
      maskSectors,
      multipath,
      jammers,
      activeCount: activeImpairmentCount({ elevCn0Model, maskSectors, multipath, jammers }),
      error: firstImpairmentError({ elevCn0Model, maskSectors, multipath, jammers }),
      setElevCn0Model,
      setMaskSectors,
      setMultipath,
      setJammers,
    }),
    [elevCn0Model, maskSectors, multipath, jammers],
  )

  const applyProfile = useCallback(
    (sig: string, notify: boolean) => {
      const p: SignalProfile | undefined = profiles[sig]
      if (!p) return
      setFs(p.fs)
      setCn0(p.cn0)
      // Always follow the physical link mode so switching to a shielded-only
      // profile cannot silently jump a near-field bench to 85 dB.
      setGain(linkGainFor(linkModeRef.current, sig))
      setAtten(p.atten_db)
      setDuration(p.duration_s)
      setLoop(p.loop)
      setGalMaxSat(p.gal_max_sat)
      setBdsMaxSat(p.bds_max_sat)
      setRouteHold(p.route_hold_s)
      setProfileApplied(sig)
      if (notify) message.success(`已应用 ${sig} 推荐参数`)
    },
    [profiles],
  )

  const changeSignal = useCallback(
    (value: string) => {
      lastProfileSignal.current = value
      setSignal(value)
      if (autoSignalProfile) applyProfile(value, true)
    },
    [applyProfile, autoSignalProfile],
  )

  const setLinkMode = useCallback((next: RfLinkMode) => {
    linkModeRef.current = next
    setLinkModeState(next)
    writeRfLinkMode(next)
    // Re-anchor the default gain to the physical chain; the slider still wins
    // until the next signal/link change.
    setGain(linkGainFor(next, signalRef.current))
    message.success(`链路模式：${next === 'shield_box' ? '屏蔽箱传导' : '近场直连'}`)
  }, [])

  // A reload (or a task started from another page) must show what is actually
  // on the air, once per session id. Later manual changes only affect the next run.
  useEffect(() => {
    if (!running || !session?.signal) return
    if (syncedSession.current === session.id) return
    syncedSession.current = session.id
    if (session.signal !== signalRef.current) setSignal(session.signal)
    // Show what is actually on the air; the next run may still change it.
    setIonoModelState(session.iono_model ?? 'off')
    setTropoModelState(session.tropo_model ?? 'off')
  }, [running, session?.id, session?.signal, session?.iono_model, session?.tropo_model])

  useEffect(() => {
    if (!autoSignalProfile || !activeProfile || lastProfileSignal.current === signal) return
    lastProfileSignal.current = signal
    applyProfile(signal, false)
  }, [activeProfile, applyProfile, autoSignalProfile, signal])

  useEffect(() => {
    const configured = status?.defaults?.defaults?.signal
    // A live session owns the picker; the saved default must not snap it back
    // mid-transmission. Do not depend on session state here: after a stop the
    // picker must keep showing the last transmitted signal.
    if (!configured || isTxActive(session?.state)) return
    setSignal(configured)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status?.defaults?.defaults?.signal])

  useEffect(() => {
    setCn0(null)
    setGain(null)
    setAtten(null)
  }, [
    status?.defaults?.defaults?.cn0,
    status?.defaults?.defaults?.gain,
    status?.defaults?.defaults?.atten_db,
  ])

  useEffect(() => {
    const configured = defaults?.defaults.start_mode
    if (configured && !startInitialized.current) {
      startInitialized.current = true
      setStartMode(configured)
      if (configured === 'custom' && defaults?.defaults.start) {
        setCustomStart(toLocalInput(defaults.defaults.start, tzOffset))
      }
    }
  }, [defaults?.defaults.start_mode, defaults?.defaults.start, tzOffset])

  const resetStartModeInit = () => {
    startInitialized.current = false
  }

  return {
    signal,
    signalInfo,
    signalImplemented,
    profiles,
    activeProfile,
    profileApplied,
    // params
    duration,
    loop,
    cn0,
    gain,
    atten,
    fs,
    galMaxSat,
    bdsMaxSat,
    routeHold,
    txChannel,
    qzssIgnoreHealth,
    ionoModel,
    tropoModel,
    elevCn0Model,
    maskSectors,
    multipath,
    jammers,
    impairments,
    impairmentError: impairments.error,
    outageRaw,
    // effective values
    effDuration,
    effCn0,
    effGain,
    effAtten,
    effLoop,
    effFsUsed,
    effGalMax,
    effBdsMax,
    effRouteHold,
    signalFreqHz,
    // validation
    capIssues,
    rfWarnings: wideband.warnings,
    parsedOutages,
    // start time
    startMode,
    customStart,
    setStartMode,
    setCustomStart,
    // setters
    setDuration,
    setLoop,
    setCn0,
    setGain,
    setAtten,
    setFs,
    setGalMaxSat,
    setBdsMaxSat,
    setRouteHold,
    setTxChannel,
    setQzssIgnoreHealth,
    setIonoModel: setIonoModelState,
    setTropoModel: setTropoModelState,
    setElevCn0Model,
    setMaskSectors,
    setMultipath,
    setJammers,
    setOutageRaw,
    setProfileApplied,
    // actions
    applyProfile,
    changeSignal,
    linkMode,
    setLinkMode,
    resetStartModeInit,
  }
}

export type TxSettingsApi = ReturnType<typeof useTxSettings>
