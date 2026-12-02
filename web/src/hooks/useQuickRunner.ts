import { useCallback, useState } from 'react'
import { Modal, message } from 'antd'
import {
  ApiError,
  startQuickSim,
  stopQuickSim,
  type QuickStartPayload,
  type QuickStatus,
} from '../lib/api'

export type QuickRunnerArgs = {
  status: QuickStatus | null
  setQuickStatus: (status: QuickStatus | null) => void
  refreshQuickStatus: () => Promise<void>
}

export type ActiveSessionInfo = {
  id?: string
  signal?: string
  state?: string
  started_at?: string
}

/** Extract the running session identity from a 409 body. */
export function sessionConflictFrom(error: unknown): ActiveSessionInfo | null {
  if (!(error instanceof ApiError) || error.status !== 409) return null
  const detail = error.detail
  if (!detail || typeof detail !== 'object') return null
  const record = detail as { reason?: string; active_session?: unknown }
  if (record.reason !== 'session_active') return null
  const active = record.active_session
  if (!active || typeof active !== 'object') return {}
  return active as ActiveSessionInfo
}

/** Start/stop the quick session and keep the shared status store in sync. */
export function useQuickRunner({ status, setQuickStatus, refreshQuickStatus }: QuickRunnerArgs) {
  const [starting, setStarting] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)

  const launch = useCallback(
    async (payload: QuickStartPayload, durationS: number) => {
      setStarting(true)
      setNotice(null)
      try {
        const session = await startQuickSim(payload)
        message.success(
          payload.mode === 'static'
            ? `静态定位任务已启动（${durationS}s）`
            : `路径模拟任务已启动（${durationS}s）`,
        )
        if (status) setQuickStatus({ ...status, session })
        void refreshQuickStatus()
      } catch (e) {
        const active = sessionConflictFrom(e)
        if (active) {
          const owner = [active.signal, active.id, active.started_at].filter(Boolean).join(' · ')
          Modal.confirm({
            title: '台架正被其它会话占用',
            content: `${owner || '未知会话'} 正在使用 B210。是否强制接管（force=true）？`,
            okText: '强制接管',
            okType: 'danger',
            cancelText: '取消',
            onOk: () => launch({ ...payload, force: true }, durationS),
          })
        } else {
          message.error(String(e))
        }
      } finally {
        setStarting(false)
      }
    },
    [status, setQuickStatus, refreshQuickStatus],
  )

  const start = useCallback(
    (payload: QuickStartPayload, durationS: number) => launch(payload, durationS),
    [launch],
  )

  const stop = useCallback(async () => {
    try {
      await stopQuickSim()
      message.info('已停止发射')
      void refreshQuickStatus()
    } catch (e) {
      message.error(String(e))
    }
  }, [refreshQuickStatus])

  return { starting, notice, setNotice, start, stop }
}
