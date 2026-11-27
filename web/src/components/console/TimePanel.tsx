import { Input, Segmented, Space, Tag, Typography } from 'antd'
import { WarningOutlined } from '@ant-design/icons'
import type { EphemerisMeta, TimeScales } from '../../lib/api'
import { fmtOffset, fmtOffsetLabel, fmtTow, fmtUtc, toLocalInput } from '../../lib/format'

const { Text } = Typography

export type TimePanelProps = {
  startMode: 'now' | 'ephemeris' | 'custom'
  customStart: string
  startIso: string
  ephMid: string
  timeScales: TimeScales | null
  tzOffset: number
  defaultEph?: EphemerisMeta | null
  startWithinEph: boolean
  onChangeStartMode: (mode: 'now' | 'ephemeris' | 'custom') => void
  onChangeCustomStart: (val: string) => void
}

export default function TimePanel({
  startMode,
  customStart,
  startIso,
  ephMid,
  timeScales,
  tzOffset,
  defaultEph,
  startWithinEph,
  onChangeStartMode,
  onChangeCustomStart,
}: TimePanelProps) {
  return (
    <div className="side-tab-body">
      <Space style={{ width: '100%', justifyContent: 'space-between' }}>
        <Text type="secondary" style={{ fontSize: 11.5 }}>
          写入导航电文的时间
        </Text>
        <Tag color="geekblue" style={{ marginInlineEnd: 0 }}>
          终端定位会显示该时间
        </Tag>
      </Space>

      <Segmented
        block
        size="small"
        style={{ marginTop: 4 }}
        value={startMode}
        onChange={(v) => {
          const next = v as 'now' | 'ephemeris' | 'custom'
          onChangeStartMode(next)
          if (next === 'custom' && !customStart) {
            onChangeCustomStart(toLocalInput(new Date().toISOString(), tzOffset))
          }
        }}
        options={[
          { label: '当前时间', value: 'now' },
          { label: '星历中点', value: 'ephemeris', disabled: !ephMid },
          { label: '自定义', value: 'custom' },
        ]}
      />

      {startMode === 'custom' && (
        <Input
          type="datetime-local"
          step="1"
          size="small"
          className="mono-num"
          style={{ width: '100%', marginTop: 4 }}
          value={customStart}
          onChange={(e) => onChangeCustomStart(e.target.value)}
        />
      )}

      <div className="time-grid">
        <div>
          <span>本地 {fmtOffsetLabel(tzOffset)}</span>
          <b className="mono-num">{fmtOffset(timeScales?.utc ?? startIso, tzOffset)}</b>
        </div>
        <div>
          <span>UTC</span>
          <b className="mono-num">{fmtUtc(timeScales?.utc ?? startIso)}</b>
        </div>
        <div>
          <span>GPS</span>
          <b className="mono-num">
            W{timeScales?.gps.week ?? '—'} · {timeScales ? fmtTow(timeScales.gps.tow) : '—'}
          </b>
        </div>
        <div>
          <span>Galileo</span>
          <b className="mono-num">
            W{timeScales?.galileo.week ?? '—'} ·{' '}
            {timeScales ? fmtTow(timeScales.galileo.tow) : '—'}
          </b>
        </div>
        <div>
          <span>BeiDou</span>
          <b className="mono-num">
            W{timeScales?.bds.week ?? '—'} · {timeScales ? fmtTow(timeScales.bds.tow) : '—'}
          </b>
        </div>
      </div>

      <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
        GPS/Galileo 与 UTC 相差{' '}
        <span className="mono-num">{timeScales?.leap_seconds ?? 18} s</span>，BDT 比 GPS 慢{' '}
        <span className="mono-num">14 s</span>。
      </Text>

      {defaultEph?.first_epoch && defaultEph?.last_epoch && (
        <Text
          type={startWithinEph ? 'secondary' : 'danger'}
          style={{ fontSize: 11, display: 'block', marginTop: 2 }}
        >
          {!startWithinEph && <WarningOutlined style={{ marginRight: 4 }} />}
          星历有效期（{fmtOffsetLabel(tzOffset)}）：
          <span className="mono-num">
            {fmtOffset(defaultEph.first_epoch, tzOffset)} ～{' '}
            {fmtOffset(defaultEph.last_epoch, tzOffset)}
          </span>
          {!startWithinEph && '；超出范围时用最新星历外推到目标时刻，外推轨道精度有限'}
        </Text>
      )}

      {startMode === 'custom' && !startIso && (
        <Text type="danger" style={{ fontSize: 12 }}>
          请选择有效的自定义时间
        </Text>
      )}
    </div>
  )
}
