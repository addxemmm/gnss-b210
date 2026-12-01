import { useCallback, useState } from 'react'
import { message } from 'antd'
import {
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

/** Start/stop the quick session and keep the shared status store in sync. */
export function useQuickRunner({ status, setQuickStatus, refreshQuickStatus }: QuickRunnerArgs) {
  const [starting, setStarting] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)

  const start = useCallback(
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
        message.error(String(e))
      } finally {
        setStarting(false)
      }
    },
    [status, setQuickStatus, refreshQuickStatus],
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
