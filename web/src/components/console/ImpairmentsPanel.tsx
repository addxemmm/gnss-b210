import { useState } from 'react'
import {
  Badge,
  Button,
  Collapse,
  Input,
  Segmented,
  Space,
  Tag,
  Tooltip,
  Typography,
} from 'antd'
import { ExperimentOutlined, PlusOutlined, QuestionCircleOutlined } from '@ant-design/icons'
import type { ElevCn0Model } from '../../lib/api'
import {
  IMPAIRMENT_PRESETS,
  applyImpairmentPreset,
  splitList,
  validateJammer,
  validateMaskSector,
  validateMultipath,
  type ImpairmentControls,
  type ImpairmentPresetId,
} from '../../lib/impairments'

const { Text } = Typography

const MULTIPATH_PRESETS = ['0.5:6:0.2', '1.5:10:1.0'] as const
const MASK_PLACEHOLDER = '例如 330:30:40'
const MULTIPATH_PLACEHOLDER = '例如 0.5:6:0.2'
const JAMMER_PLACEHOLDER = '例如 band:0:18:45:65 或 cw:1250:12:20:40'

export type ImpairmentsPanelProps = ImpairmentControls & {
  running?: boolean
}

function addUnique(items: string[], additions: string[]): string[] {
  const out = [...items]
  for (const item of additions) if (!out.includes(item)) out.push(item)
  return out
}

/**
 * M15-2 physical-layer impairments.  Collapsed by default so the everyday
 * bench flow stays short; the badge counts every non-default field.
 */
export default function ImpairmentsPanel({
  elevCn0Model,
  maskSectors,
  multipath,
  jammers,
  activeCount,
  error,
  setElevCn0Model,
  setMaskSectors,
  setMultipath,
  setJammers,
  running = false,
}: ImpairmentsPanelProps) {
  const [maskDraft, setMaskDraft] = useState('')
  const [maskError, setMaskError] = useState<string | null>(null)
  const [jammerDraft, setJammerDraft] = useState('')
  const [jammerError, setJammerError] = useState<string | null>(null)

  const multipathError = multipath.trim() ? validateMultipath(multipath) : null

  const applyPreset = (id: ImpairmentPresetId) => {
    const next = applyImpairmentPreset(
      { elevCn0Model, maskSectors, multipath, jammers },
      id,
    )
    setElevCn0Model(next.elevCn0Model)
    setMaskSectors(next.maskSectors)
    setMultipath(next.multipath)
    setJammers(next.jammers)
    setMaskError(null)
    setJammerError(null)
  }

  const addMask = () => {
    const items = splitList(maskDraft)
    if (!items.length) {
      setMaskError(validateMaskSector(''))
      return
    }
    for (const item of items) {
      const err = validateMaskSector(item)
      if (err) {
        setMaskError(err)
        return
      }
    }
    setMaskSectors(addUnique(maskSectors, items))
    setMaskDraft('')
    setMaskError(null)
  }

  const addJammer = () => {
    const items = splitList(jammerDraft)
    if (!items.length) {
      setJammerError(validateJammer(''))
      return
    }
    for (const item of items) {
      const err = validateJammer(item)
      if (err) {
        setJammerError(err)
        return
      }
    }
    setJammers(addUnique(jammers, items))
    setJammerDraft('')
    setJammerError(null)
  }

  return (
    <Collapse
      size="small"
      ghost
      className="impairment-collapse"
      items={[
        {
          key: 'm15-2',
          label: (
            <Space size={6} wrap>
              <ExperimentOutlined />
              <Text style={{ fontSize: 12, fontWeight: 600 }}>信道与物理损伤</Text>
              <span className="mono-num" style={{ color: 'var(--text-muted)' }}>
                (M15-2)
              </span>
              <Badge
                count={activeCount}
                showZero
                size="small"
                color={activeCount ? '#2563eb' : '#94a3b8'}
              />
              {running ? (
                <Tag color="processing" style={{ marginInlineEnd: 0 }}>
                  下次任务生效
                </Tag>
              ) : null}
            </Space>
          ),
          children: (
            <div className="impairment-box">
              <div className="impairment-presets">
                <Text type="secondary" style={{ fontSize: 11.5 }}>
                  快速预设
                </Text>
                <Space size={4} wrap>
                  {IMPAIRMENT_PRESETS.map((preset) => (
                    <Button
                      key={preset.id}
                      size="small"
                      disabled={running}
                      onClick={() => applyPreset(preset.id)}
                    >
                      {preset.label}
                    </Button>
                  ))}
                </Space>
              </div>
              <div className="impairment-row">
                <Space size={4} style={{ width: 96 }}>
                  <Text type="secondary" style={{ fontSize: 11.5 }}>
                    仰角 C/N0
                  </Text>
                  <Tooltip title="Hemisphere 模型按卫星仰角衰减 C/N0（低仰角更弱），接近真实半波偶极子/半球方向图；关闭时为固定 C/N0。">
                    <QuestionCircleOutlined style={{ color: '#64748b', cursor: 'help' }} />
                  </Tooltip>
                </Space>
                <Segmented
                  size="small"
                  block
                  disabled={running}
                  value={elevCn0Model}
                  onChange={(v) => setElevCn0Model(v as ElevCn0Model)}
                  options={[
                    { label: '关闭', value: 'off' },
                    { label: 'Hemisphere', value: 'hemisphere' },
                  ]}
                  style={{ flex: 1 }}
                />
              </div>

              <div>
                <Space size={4} style={{ marginBottom: 2 }}>
                  <Text type="secondary" style={{ fontSize: 11.5 }}>
                    扇区掩码
                  </Text>
                  <Tooltip title="方位区间 + 最小仰角；该扇区内的卫星被压制（AZ1:AZ2:MIN_ELEV_DEG）。可添加多个。">
                    <QuestionCircleOutlined style={{ color: '#64748b', cursor: 'help' }} />
                  </Tooltip>
                </Space>
                <Space.Compact style={{ width: '100%' }}>
                  <Input
                    size="small"
                    className="mono-num"
                    disabled={running}
                    placeholder={MASK_PLACEHOLDER}
                    value={maskDraft}
                    status={maskError ? 'error' : undefined}
                    onChange={(e) => {
                      setMaskDraft(e.target.value)
                      setMaskError(e.target.value.trim() ? validateMaskSector(e.target.value) : null)
                    }}
                    onPressEnter={addMask}
                  />
                  <Button
                    size="small"
                    icon={<PlusOutlined />}
                    disabled={running}
                    onClick={addMask}
                  >
                    添加
                  </Button>
                </Space.Compact>
                {maskError ? (
                  <Text type="danger" style={{ fontSize: 11, display: 'block', marginTop: 2 }}>
                    {maskError}
                  </Text>
                ) : null}
                {maskSectors.length ? (
                  <Space size={4} wrap style={{ marginTop: 4 }}>
                    {maskSectors.map((item) => (
                      <Tag
                        key={item}
                        className="mono-num"
                        closable={!running}
                        onClose={() => setMaskSectors(maskSectors.filter((v) => v !== item))}
                      >
                        {item}
                      </Tag>
                    ))}
                  </Space>
                ) : null}
              </div>

              <div>
                <Space size={4} style={{ marginBottom: 2 }}>
                  <Text type="secondary" style={{ fontSize: 11.5 }}>
                    多径
                  </Text>
                  <Tooltip title="单条多径回波：延迟 chip、相对衰减 dB、多普勒 Hz（DELAY_CHIPS:ATTEN_DB:DOPP_HZ）。">
                    <QuestionCircleOutlined style={{ color: '#64748b', cursor: 'help' }} />
                  </Tooltip>
                </Space>
                <Input
                  size="small"
                  allowClear
                  className="mono-num"
                  disabled={running}
                  placeholder={MULTIPATH_PLACEHOLDER}
                  value={multipath}
                  status={multipathError ? 'error' : undefined}
                  onChange={(e) => setMultipath(e.target.value)}
                />
                {multipathError ? (
                  <Text type="danger" style={{ fontSize: 11, display: 'block', marginTop: 2 }}>
                    {multipathError}
                  </Text>
                ) : (
                  <Space size={4} wrap style={{ marginTop: 3 }}>
                    {MULTIPATH_PRESETS.map((preset) => (
                      <Button
                        key={preset}
                        size="small"
                        disabled={running}
                        type={multipath.trim() === preset ? 'primary' : 'default'}
                        onClick={() => setMultipath(preset)}
                      >
                        <span className="mono-num">{preset}</span>
                      </Button>
                    ))}
                  </Space>
                )}
              </div>

              <div>
                <Space size={4} style={{ marginBottom: 2 }}>
                  <Text type="secondary" style={{ fontSize: 11.5 }}>
                    干扰
                  </Text>
                  <Tooltip title="CW 单音或带内干扰：类型:偏移Hz:干信比dB:开始秒:结束秒。可添加多个。">
                    <QuestionCircleOutlined style={{ color: '#64748b', cursor: 'help' }} />
                  </Tooltip>
                </Space>
                <Space.Compact style={{ width: '100%' }}>
                  <Input
                    size="small"
                    className="mono-num"
                    disabled={running}
                    placeholder={JAMMER_PLACEHOLDER}
                    value={jammerDraft}
                    status={jammerError ? 'error' : undefined}
                    onChange={(e) => {
                      setJammerDraft(e.target.value)
                      setJammerError(e.target.value.trim() ? validateJammer(e.target.value) : null)
                    }}
                    onPressEnter={addJammer}
                  />
                  <Button
                    size="small"
                    icon={<PlusOutlined />}
                    disabled={running}
                    onClick={addJammer}
                  >
                    添加
                  </Button>
                </Space.Compact>
                {jammerError ? (
                  <Text type="danger" style={{ fontSize: 11, display: 'block', marginTop: 2 }}>
                    {jammerError}
                  </Text>
                ) : null}
                {jammers.length ? (
                  <Space size={4} wrap style={{ marginTop: 4 }}>
                    {jammers.map((item) => (
                      <Tag
                        key={item}
                        className="mono-num"
                        closable={!running}
                        onClose={() => setJammers(jammers.filter((v) => v !== item))}
                      >
                        {item}
                      </Tag>
                    ))}
                  </Space>
                ) : null}
              </div>

              {error ? (
                <Text type="danger" style={{ fontSize: 11 }}>
                  无法启动：{error}
                </Text>
              ) : (
                <Text type="secondary" style={{ fontSize: 10.5 }}>
                  留空表示无损伤；三项空白时不向 gnss-sim 追加任何参数。
                </Text>
              )}
            </div>
          ),
        },
      ]}
    />
  )
}
