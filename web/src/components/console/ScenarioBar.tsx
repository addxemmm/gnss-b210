import { Button, Space, Tooltip, Typography } from 'antd'
import { ThunderboltOutlined } from '@ant-design/icons'
import { SCENARIO_PRESETS } from '../../lib/presets'

const { Text } = Typography

export type ScenarioBarProps = {
  activeId: string | null
  disabled?: boolean
  onApply: (id: string) => void
}

/** One-click experiment templates; every field stays editable afterwards. */
export default function ScenarioBar({ activeId, disabled, onApply }: ScenarioBarProps) {
  return (
    <div className="scenario-bar">
      <Space size={6} className="scenario-bar-label">
        <ThunderboltOutlined style={{ color: '#f59e0b' }} />
        <Text strong style={{ fontSize: 12 }}>
          一键场景
        </Text>
      </Space>
      <div className="scenario-bar-items">
        {SCENARIO_PRESETS.map((preset) => (
          <Tooltip key={preset.id} title={preset.hint}>
            <Button
              size="small"
              disabled={disabled}
              type={activeId === preset.id ? 'primary' : 'default'}
              className="scenario-chip"
              onClick={() => onApply(preset.id)}
            >
              <span className="scenario-emoji">{preset.emoji}</span>
              {preset.label}
            </Button>
          </Tooltip>
        ))}
      </div>
    </div>
  )
}
