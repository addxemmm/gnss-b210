import { useEffect, useState } from 'react'
import { App as AntApp, Input, Modal } from 'antd'
import { renameJob, type Job } from '../../lib/api'

export default function JobRenameModal({
  open,
  job,
  onClose,
  onRenamed,
}: {
  open: boolean
  job: Job | null
  onClose: () => void
  onRenamed: () => void | Promise<void>
}) {
  const { message } = AntApp.useApp()
  const [value, setValue] = useState('')
  const [renaming, setRenaming] = useState(false)

  useEffect(() => {
    if (open && job) setValue(job.name)
  }, [open, job])

  const submitRename = async () => {
    if (!job) return
    const name = value.trim()
    if (!name) {
      message.warning('任务名不能为空')
      return
    }
    setRenaming(true)
    try {
      await renameJob(job.id, name)
      message.success('已重命名')
      onClose()
      await onRenamed()
    } catch (e) {
      message.error(String(e))
    } finally {
      setRenaming(false)
    }
  }

  return (
    <Modal
      open={open}
      title="重命名任务"
      okText="保存"
      cancelText="取消"
      confirmLoading={renaming}
      onOk={submitRename}
      onCancel={onClose}
    >
      <Input
        value={value}
        onChange={(e) => setValue(e.target.value)}
        placeholder="任务名"
        maxLength={120}
        onPressEnter={submitRename}
      />
    </Modal>
  )
}
