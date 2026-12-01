import { useEffect, useMemo, useState } from 'react'
import { getTimeScales, type QuickStatus, type TimeScales } from '../lib/api'
import { isoFromLocal } from '../lib/format'

export type SimStartMode = 'now' | 'ephemeris' | 'custom'

/** Resolve the simulation start time and its ephemeris coverage window. */
export function useSimTime(args: {
  status: QuickStatus | null
  startMode: SimStartMode
  customStart: string
  tzOffset: number
  clock: number
}) {
  const { status, startMode, customStart, tzOffset, clock } = args
  const [timeScales, setTimeScales] = useState<TimeScales | null>(null)
  const defaultEph = status?.defaults?.ephemeris
  const now10 = Math.floor(clock / 10_000) * 10_000

  const ephMid = useMemo(() => {
    const first = defaultEph?.first_epoch
    const last = defaultEph?.last_epoch
    if (!first || !last) return ''
    const a = new Date(first).getTime()
    const b = new Date(last).getTime()
    if (Number.isNaN(a) || Number.isNaN(b) || b <= a) return ''
    return new Date(a + (b - a) / 2).toISOString()
  }, [defaultEph?.first_epoch, defaultEph?.last_epoch])

  const startIso =
    startMode === 'custom'
      ? isoFromLocal(customStart, tzOffset)
      : startMode === 'ephemeris'
        ? ephMid
        : new Date(now10).toISOString()

  useEffect(() => {
    let cancelled = false
    getTimeScales(startIso || undefined)
      .then((s) => !cancelled && setTimeScales(s))
      .catch(() => !cancelled && setTimeScales(null))
    return () => {
      cancelled = true
    }
  }, [startIso])

  const ephFirstMs = defaultEph?.first_epoch ? new Date(defaultEph.first_epoch).getTime() : NaN
  const ephLastMs = defaultEph?.last_epoch ? new Date(defaultEph.last_epoch).getTime() : NaN
  const startMs = startIso ? new Date(startIso).getTime() : NaN
  const startWithinEph =
    !defaultEph ||
    (Number.isFinite(ephFirstMs) &&
      Number.isFinite(ephLastMs) &&
      Number.isFinite(startMs) &&
      startMs >= ephFirstMs &&
      startMs <= ephLastMs)

  return { startIso, ephMid, timeScales, startWithinEph, defaultEph }
}

export type SimTimeApi = ReturnType<typeof useSimTime>
