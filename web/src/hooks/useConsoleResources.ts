import { useEffect, useState } from 'react'
import {
  getAppSettings,
  getDevices,
  getGnssCapabilities,
  getMotionPresets,
  getRoutes,
  type GnssCapabilities,
  type MotionPreset,
  type RouteItem,
  type SdrDriverSpec,
} from '../lib/api'
import { useAppStore } from '../store/appStore'

export type DriverInfo = { name: string; planned: string[] }

/**
 * One-time console resources: quick status (store), motion presets, signal
 * capabilities, active SDR limits, saved routes and UI preferences.
 */
export function useConsoleResources() {
  const status = useAppStore((s) => s.quickStatus)
  const setQuickStatus = useAppStore((s) => s.setQuickStatus)
  const refreshQuickStatus = useAppStore((s) => s.refreshQuickStatus)

  const [presets, setPresets] = useState<MotionPreset[]>([])
  const [caps, setCaps] = useState<GnssCapabilities | null>(null)
  const [deviceCap, setDeviceCap] = useState<SdrDriverSpec | null>(null)
  const [driverInfo, setDriverInfo] = useState<DriverInfo>({ name: '', planned: [] })
  const [routes, setRoutes] = useState<RouteItem[]>([])
  const [tzOffset, setTzOffset] = useState(480)
  const [autoSignalProfile, setAutoSignalProfile] = useState(true)

  useEffect(() => {
    let cancelled = false
    getMotionPresets()
      .then((v) => !cancelled && setPresets(v))
      .catch(() => !cancelled && setPresets([]))
    getGnssCapabilities()
      .then((v) => !cancelled && setCaps(v))
      .catch(() => !cancelled && setCaps(null))
    getDevices()
      .then((d) => {
        if (cancelled) return
        const active = d.devices.find((x) => x.driver === d.active_driver) ?? d.devices[0]
        setDeviceCap(active?.capabilities ?? null)
        setDriverInfo({
          name: active?.capabilities?.name ?? '',
          planned: d.drivers.filter((x) => x.status !== 'active').map((x) => x.name),
        })
      })
      .catch(() => !cancelled && setDeviceCap(null))
    getRoutes()
      .then((v) => !cancelled && setRoutes(v))
      .catch(() => !cancelled && setRoutes([]))
    getAppSettings()
      .then((s) => {
        if (cancelled) return
        setTzOffset(s.ui.timezone_offset_min)
        setAutoSignalProfile(s.ui.auto_signal_profile)
      })
      .catch(() => !cancelled && setTzOffset(480))
    return () => {
      cancelled = true
    }
  }, [])

  useEffect(() => {
    void refreshQuickStatus()
  }, [refreshQuickStatus])

  return {
    status,
    setQuickStatus,
    refreshQuickStatus,
    presets,
    caps,
    deviceCap,
    driverInfo,
    routes,
    setRoutes,
    tzOffset,
    autoSignalProfile,
  }
}
