import { useEffect, useState } from 'react'
import { Button, Drawer, List, Modal, Space, Tag, Typography } from 'antd'
import { CopyOutlined, DownloadOutlined, EyeOutlined, FileOutlined } from '@ant-design/icons'
import TruthSpark from '../common/TruthSpark'
import { getJobArtifact, getTruthSample, type Job, type TruthSample } from '../../lib/api'
import { formatBytes } from '../../lib/format'

const { Text } = Typography

function getArtifactMeta(name: string): { label: string; color: string } {
  const lower = name.toLowerCase()
  if (lower.endsWith('.iq')) return { label: 'IQ 基带', color: 'geekblue' }
  if (lower.includes('truth') || lower.endsWith('.csv')) return { label: '真值轨迹', color: 'cyan' }
  if (lower.endsWith('.log') || lower.endsWith('.txt')) return { label: '日志', color: 'default' }
  if (lower.endsWith('.json')) return { label: '元数据', color: 'purple' }
  return { label: '产物', color: 'blue' }
}

function canPreview(name: string): boolean {
  return /\.(json|csv|txt|log|md|ya?ml|xml)$/i.test(name)
}

export default function JobArtifactsDrawer({
  open,
  job,
  onClose,
}: {
  open: boolean
  job: Job | null
  onClose: () => void
}) {
  const [truthPreview, setTruthPreview] = useState<TruthSample | null>(null)
  const [preview, setPreview] = useState<{ name: string; text: string } | null>(null)
  const [previewLoading, setPreviewLoading] = useState(false)

  useEffect(() => {
    if (!open || !job) return
    setPreview(null)
    setTruthPreview(null)
    if (!job.artifacts.some((name) => name.toLowerCase().includes('truth'))) return
    let cancelled = false
    void getTruthSample('job', job.id, 120)
      .then((doc) => {
        if (!cancelled) setTruthPreview(doc)
      })
      .catch(() => {
        if (!cancelled) setTruthPreview(null)
      })
    return () => {
      cancelled = true
    }
  }, [open, job])

  const previewArtifact = async (target: Job, name: string) => {
    setPreviewLoading(true)
    setPreview({ name, text: '正在读取…' })
    try {
      const text = await getJobArtifact(target.id, name)
      const lines = text.split('\n')
      const shown = name.toLowerCase().endsWith('.csv')
        ? [...lines.slice(0, 20), '…', ...lines.slice(-5)].join('\n')
        : lines.slice(0, 80).join('\n')
      setPreview({ name, text: shown.trim() || '（空文件）' })
    } catch (e) {
      setPreview({ name, text: String(e) })
    } finally {
      setPreviewLoading(false)
    }
  }

  return (
    <>
      <Drawer
        open={open}
        title={job ? `产物 · ${job.name}` : '产物'}
        width={660}
        placement="right"
        onClose={onClose}
        extra={
          <Button size="small" onClick={onClose}>
            关闭
          </Button>
        }
      >
        {job?.artifacts.length ? (
          <>
            <TruthSpark truth={truthPreview} />
            <List
              size="small"
              bordered
              dataSource={job.artifacts}
              renderItem={(name) => {
                const meta = getArtifactMeta(name)
                const isIq = name.toLowerCase().endsWith('.iq')
                return (
                  <List.Item
                    actions={[
                      canPreview(name) ? (
                        <Button
                          key="preview"
                          type="link"
                          size="small"
                          icon={<EyeOutlined />}
                          loading={previewLoading && preview?.name === name}
                          onClick={() => void previewArtifact(job, name)}
                        >
                          预览
                        </Button>
                      ) : null,
                      <Button
                        key="download"
                        type="link"
                        size="small"
                        icon={<DownloadOutlined />}
                        href={`/api/v1/jobs/${job.id}/artifacts/${encodeURIComponent(name)}`}
                        target="_blank"
                        rel="noreferrer"
                      >
                        下载
                      </Button>,
                    ].filter(Boolean)}
                  >
                    <List.Item.Meta
                      avatar={<FileOutlined style={{ color: '#2563eb' }} />}
                      title={
                        <Space size={8} wrap>
                          <Text code className="mono-num">
                            {name}
                          </Text>
                          <Tag color={meta.color}>{meta.label}</Tag>
                        </Space>
                      }
                      description={
                        isIq && typeof job.disk_bytes === 'number' ? (
                          <Text type="secondary" className="mono-num" style={{ fontSize: 12 }}>
                            任务总占用 {formatBytes(job.disk_bytes)}（主要为原始 IQ 文件）
                          </Text>
                        ) : undefined
                      }
                    />
                  </List.Item>
                )
              }}
            />
          </>
        ) : (
          <Text type="secondary">该任务还没有产物（可能尚未启动）。</Text>
        )}
      </Drawer>

      <Modal
        open={Boolean(preview)}
        title={preview ? `行内预览 · ${preview.name}` : '行内预览'}
        width={820}
        onCancel={() => setPreview(null)}
        footer={
          <Space>
            <Button
              icon={<CopyOutlined />}
              onClick={() => {
                if (preview) void navigator.clipboard?.writeText(preview.text)
              }}
            >
              复制
            </Button>
            <Button type="primary" onClick={() => setPreview(null)}>
              关闭
            </Button>
          </Space>
        }
      >
        <pre className="log-terminal">{preview?.text}</pre>
      </Modal>
    </>
  )
}
