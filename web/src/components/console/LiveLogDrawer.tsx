import { useEffect, useMemo, useRef, useState } from 'react'
import { App as AntApp, Button, Drawer, Input, Space, Switch, Tag, Tooltip, Typography } from 'antd'
import { CopyOutlined, ReloadOutlined, WarningOutlined } from '@ant-design/icons'
import { getQuickLog } from '../../lib/api'
import { classifyLogLine } from '../../lib/telemetry'

const { Text } = Typography

export type LiveLogDrawerProps = {
  open: boolean
  onClose: () => void
  /** Changes when a new session starts, so the drawer refetches immediately. */
  sessionId?: string | null
  fetchLog?: (lines: number) => Promise<string>
  lines?: number
}

/**
 * Collapsible live log panel: 1.5 s auto-follow, keyword filter,
 * ERROR/WARN/UNDERFLOW highlighting and one-click copy. It deliberately keeps
 * the map and parameter panel interactive (no modal mask).
 */
export default function LiveLogDrawer({
  open,
  onClose,
  sessionId,
  fetchLog = getQuickLog,
  lines = 200,
}: LiveLogDrawerProps) {
  const { message } = AntApp.useApp()
  const [text, setText] = useState('')
  const [auto, setAuto] = useState(true)
  const [follow, setFollow] = useState(true)
  const [filter, setFilter] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [reloadKey, setReloadKey] = useState(0)
  const bodyRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    let cancelled = false
    const load = async () => {
      setLoading(true)
      try {
        const next = await fetchLog(lines)
        if (!cancelled) {
          setText(next || '（暂无日志输出）')
          setError(null)
        }
      } catch (e) {
        if (!cancelled) setError(String(e))
      } finally {
        if (!cancelled) setLoading(false)
      }
    }
    void load()
    if (!auto) {
      return () => {
        cancelled = true
      }
    }
    const timer = window.setInterval(() => void load(), 1500)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [open, auto, sessionId, fetchLog, lines, reloadKey])

  const allLines = useMemo(() => text.split('\n'), [text])
  const visible = useMemo(() => {
    const term = filter.trim().toLowerCase()
    return term ? allLines.filter((l) => l.toLowerCase().includes(term)) : allLines
  }, [allLines, filter])

  const stats = useMemo(() => {
    let errors = 0
    let warns = 0
    let underflows = 0
    for (const line of allLines) {
      const kind = classifyLogLine(line)
      if (kind === 'error') errors++
      else if (kind === 'warn') warns++
      else if (kind === 'underflow') underflows++
    }
    return { errors, warns, underflows }
  }, [allLines])

  useEffect(() => {
    if (!follow || !open) return
    const el = bodyRef.current
    if (el) el.scrollTop = el.scrollHeight
  }, [visible, follow, open])

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(visible.join('\n'))
      message.success('日志已复制')
    } catch {
      message.error('复制失败，请手动选择文本')
    }
  }

  return (
    <Drawer
      title={
        <Space size={8} wrap>
          <span>实时日志</span>
          {sessionId ? <Tag color="blue">{sessionId}</Tag> : null}
          {stats.underflows > 0 ? (
            <Tag color="red" icon={<WarningOutlined />}>
              UNDERFLOW ×{stats.underflows}
            </Tag>
          ) : (
            <Tag color="green">UF 0</Tag>
          )}
          {stats.errors > 0 ? <Tag color="red">ERROR {stats.errors}</Tag> : null}
          {stats.warns > 0 ? <Tag color="orange">WARN {stats.warns}</Tag> : null}
        </Space>
      }
      placement="right"
      width={720}
      open={open}
      onClose={onClose}
      mask={false}
      styles={{ body: { padding: 0, display: 'flex', flexDirection: 'column', height: '100%' } }}
      extra={
        <Space size={8}>
          <Tooltip title="每 1.5 s 自动刷新">
            <Space size={4}>
              <Text type="secondary" style={{ fontSize: 12 }}>
                自动
              </Text>
              <Switch size="small" checked={auto} onChange={setAuto} />
            </Space>
          </Tooltip>
          <Tooltip title="滚动到最新一行">
            <Space size={4}>
              <Text type="secondary" style={{ fontSize: 12 }}>
                跟随
              </Text>
              <Switch size="small" checked={follow} onChange={setFollow} />
            </Space>
          </Tooltip>
          <Button
            size="small"
            icon={<ReloadOutlined />}
            loading={loading}
            onClick={() => setReloadKey((k) => k + 1)}
          >
            刷新
          </Button>
          <Button size="small" icon={<CopyOutlined />} onClick={() => void copy()}>
            复制
          </Button>
        </Space>
      }
    >
      <div className="live-log-toolbar">
        <Input
          size="small"
          allowClear
          placeholder="筛选关键字（如 underflow / B1I / error）"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <Text type="secondary" style={{ fontSize: 11.5 }}>
          显示 {visible.length}/{allLines.length} 行
        </Text>
      </div>
      <div className="live-log-body" ref={bodyRef}>
        {error ? (
          <Text type="danger">{error}</Text>
        ) : (
          visible.map((line, i) => {
            const kind = classifyLogLine(line)
            return (
              <div key={`${i}-${line.slice(0, 12)}`} className={`live-log-line log-${kind}`}>
                {line || ' '}
              </div>
            )
          })
        )}
      </div>
    </Drawer>
  )
}
