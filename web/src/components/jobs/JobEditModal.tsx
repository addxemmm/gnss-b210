import { useEffect, useState } from 'react'
import { Alert, App as AntApp, Col, Form, InputNumber, Modal, Row } from 'antd'
import { editJob, type Job } from '../../lib/api'

export default function JobEditModal({
  open,
  job,
  onClose,
  onSaved,
}: {
  open: boolean
  job: Job | null
  onClose: () => void
  onSaved: () => void | Promise<void>
}) {
  const { message } = AntApp.useApp()
  const [editForm] = Form.useForm()
  const [saving, setSaving] = useState(false)

  useEffect(() => {
    if (!open || !job) return
    const p = job.params ?? {}
    editForm.setFieldsValue({
      duration_s: p.duration_s,
      fs: p.fs,
      freq: p.freq,
      cn0: p.cn0,
      gain: p.gain ?? 85,
      atten_db: p.atten_db ?? 0,
      max_sat: p.max_sat ?? 12,
      gal_max_sat: p.gal_max_sat ?? 8,
      bds_max_sat: p.bds_max_sat ?? 10,
    })
  }, [open, job, editForm])

  const submitEdit = async () => {
    if (!job) return
    const values = await editForm.validateFields()
    setSaving(true)
    try {
      await editJob(job.id, { params: values })
      message.success(
        job.state === 'running' ? '参数已保存，将在下次启动生效' : '任务参数已更新',
      )
      onClose()
      await onSaved()
    } catch (e) {
      message.error(String(e))
    } finally {
      setSaving(false)
    }
  }

  return (
    <Modal
      open={open}
      title={job ? `编辑参数 · ${job.name}` : '编辑参数'}
      width={640}
      okText="保存"
      cancelText="取消"
      confirmLoading={saving}
      onOk={submitEdit}
      onCancel={onClose}
    >
      <Alert
        type="info"
        showIcon
        style={{ marginBottom: 12 }}
        message={
          job?.state === 'running'
            ? '任务正在运行；修改将在下次启动时生效。'
            : '修改后重新启动任务即可使用新参数。'
        }
      />
      <Form form={editForm} layout="vertical">
        <Row gutter={12}>
          <Col span={8}>
            <Form.Item name="duration_s" label="时长 s">
              <InputNumber min={1} max={600} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col span={8}>
            <Form.Item name="fs" label="采样率 Hz">
              <InputNumber min={2000000} max={61440000} step={100000} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col span={8}>
            <Form.Item name="freq" label="中心频率 Hz">
              <InputNumber
                min={50000000}
                max={6000000000}
                step={1000000}
                style={{ width: '100%' }}
              />
            </Form.Item>
          </Col>
          <Col span={8}>
            <Form.Item name="cn0" label="CN0 dBHz">
              <InputNumber min={20} max={60} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col span={8}>
            <Form.Item name="gain" label="发射增益 dB">
              <InputNumber min={0} max={89.75} step={0.25} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col span={8}>
            <Form.Item name="atten_db" label="数字衰减 dB">
              <InputNumber min={0} max={90} step={0.5} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col span={8}>
            <Form.Item name="max_sat" label="GPS 最大卫星数">
              <InputNumber min={1} max={32} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col span={8}>
            <Form.Item name="gal_max_sat" label="Galileo 最大卫星数">
              <InputNumber min={0} max={32} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col span={8}>
            <Form.Item name="bds_max_sat" label="BeiDou 最大卫星数">
              <InputNumber min={0} max={32} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
        </Row>
      </Form>
    </Modal>
  )
}
