import type { QuickSession } from './api'

export const ACTIVE_TX_STATES = [
  'queued',
  'generating',
  'starting_tx',
  'transmitting',
] as const

export function isTxActive(state?: string | null): boolean {
  return Boolean(state) && (ACTIVE_TX_STATES as readonly string[]).includes(state as string)
}

export type SceneModeName = 'static' | 'route'

function modeText(mode: SceneModeName | null | undefined): string {
  return mode === 'route' ? '路径运动' : '静态定位'
}

export type SignalScope = {
  /** A session is queued/generating/starting/txing right now. */
  active: boolean
  /** Signal actually on the air, only while a session is active. */
  liveSignal: string | null
  liveMode: SceneModeName | null
  /** Signal of the most recent session once it is no longer active. */
  lastSignal: string | null
  /** Ready-to-render status text: never mixes the live signal with the picker. */
  label: string
  /** The picker selection differs from what is on the air. */
  mismatch: boolean
}

/**
 * Keep the "what is transmitting" and "what will transmit next" concepts apart.
 *
 * The console used to render the picker selection everywhere, so after a page
 * reload a running BeiDou session was still labelled "GPS L1 C/A". This helper
 * makes the live session authoritative for the status bar.
 */
export function describeSignalScope(
  session: Pick<QuickSession, 'state' | 'signal' | 'mode'> | null,
  pendingSignal: string,
  pendingMode: SceneModeName,
): SignalScope {
  const active = isTxActive(session?.state)
  const liveSignal = (active ? session?.signal : null) ?? null
  const liveMode = (active ? session?.mode : null) ?? null
  const lastSignal = (!active ? session?.signal : null) ?? null
  const shownSignal = liveSignal ?? pendingSignal
  return {
    active,
    liveSignal,
    liveMode,
    lastSignal,
    label: `${active ? '发射中' : '待发射'} · ${modeText(active ? liveMode : pendingMode)} · ${shownSignal}`,
    mismatch: Boolean(liveSignal && liveSignal !== pendingSignal),
  }
}
