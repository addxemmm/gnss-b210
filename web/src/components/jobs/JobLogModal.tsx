import { useEffect, useState } from 'react'
import { App as AntApp, Button, Modal, Space, Switch, Typography } from 'antd'
import { CopyOutlined, ReloadOutlined } from '@ant-design/icons'
import { getJobLogs, type Job } from '../../lib/api'

const { Text } = Typography

export default function JobLogModal({
  open,
  job,
  onClose,
}: {
  open: boolean
  job: Job | null
  onClose: () => void
}) {
  const { message } = AntApp.useApp()
  const [logs, setLogs] = useState('')
  const [autoRefresh, setAutoRefresh] = useState(true)

  useEffect(() => {
    if (!open || !job) return
    void getJobLogs(job.id)
      .then((text) => setLogs(text))
      .catch((e) => setLogs(String(e)))
  }, [open, job])

  useEffect(() => {
    if (!open || !autoRefresh || !job) return
    const timer = window.setInterval(() => {
      void getJobLogs(job.id)
        .then((text) => setLogs(text))
        .catch(() => {})
    }, 3000)
    return () => window.clearInterval(timer)
  }, [open, autoRefresh, job])

  const refreshLogs = async () => {
    if (!job) return
    try {
      setLogs(await getJobLogs(job.id))
    } catch (e) {
      message.error(String(e))
    }
  }

  const copyLogs = async () => {
    try {
      await navigator.clipboard.writeText(logs || '')
      message.success('日志已复制到剪贴板')
    } catch {
      message.error('复制失败，请手动选择复制')
    }
  }

  return (
    <Modal
      open={open}
      title={
        <Space wrap style={{ width: '100%', justifyContent: 'space-between', paddingRight: 28 }}>
          <span>{job ? `日志 · ${job.name}` : '日志'}</span>
          <Space size={8}>
            <Text type="secondary" style={{ fontSize: 12, fontWeight: 400 }}>
              自动刷新 (3s)
            </Text>
            <Switch size="small" checked={autoRefresh} onChange={setAutoRefresh} />
          </Space>
        </Space>
      }
      width={900}
      onCancel={onClose}
      footer={[
        <Button key="copy" icon={<CopyOutlined />} onClick={() => void copyLogs()}>
          复制日志
        </Button>,
        <Button key="refresh" icon={<ReloadOutlined />} onClick={() => void refreshLogs()}>
          刷新
        </Button>,
        <Button key="close" type="primary" onClick={onClose}>
          关闭
        </Button>,
      ]}
    >
      <pre className="log-terminal">{logs || '（空）'}</pre>
    </Modal>
  )
}
