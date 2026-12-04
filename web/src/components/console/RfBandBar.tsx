import { Tooltip } from 'antd'
import { rfBandPlan } from '../../lib/rfBand'
import type { IonoModel, TropoModel } from '../../lib/api'

export type RfBandBarProps = {
  signal: string
  freqHz: number
  fsHz: number
  mcrHz?: number | null
  ionoModel?: IonoModel
  tropoModel?: TropoModel
}

const VIEW_W = 340
const VIEW_H = 104
const PLOT_LEFT = 16
const PLOT_RIGHT = VIEW_W - 16
const CENTER_X = VIEW_W / 2
const BAND_TOP = 26
const BAND_HEIGHT = 26
const AXIS_Y = BAND_TOP + BAND_HEIGHT

function fmtMhz(value: number, digits = 3): string {
  return `${value.toFixed(digits)} MHz`
}

/** Pure-SVG RF band plan bar: centre, capture window, carrier lobes, MCR. */
export default function RfBandBar({
  signal,
  freqHz,
  fsHz,
  mcrHz,
  ionoModel = 'off',
  tropoModel = 'off',
}: RfBandBarProps) {
  const plan = rfBandPlan({ signal, freqHz, fsHz, mcrHz, ionoModel, tropoModel })
  const halfCapture = plan.bwMhz / 2
  const fdma = plan.fdmaRangeMhz
  const maxLobe = plan.lobes.reduce((acc, lobe) => Math.max(acc, Math.abs(lobe.offsetMHz)), 0)
  const halfSpan = Math.max(
    halfCapture,
    maxLobe + 1.2,
    fdma ? Math.max(Math.abs(fdma[0]), Math.abs(fdma[1])) + 0.8 : 0,
    0.5,
  )
  const pxPerMhz = (PLOT_RIGHT - PLOT_LEFT) / 2 / halfSpan
  const xFor = (offsetMHz: number) => CENTER_X + offsetMHz * pxPerMhz
  const hasMcr = plan.mcrMhz != null

  return (
    <div className="rf-band">
      <div className="rf-band-head">
        <span className="rf-band-title">
          RF <b className="mono-num">{fmtMhz(plan.centerMhz)}</b>
          <span className="rf-band-sep">·</span>
          <span className="mono-num">{plan.label}</span>
        </span>
        <span className="rf-band-meta mono-num">
          BW {plan.bwMhz.toFixed(2)} MHz
          {hasMcr ? ` · MCR ${plan.mcrMhz!.toFixed(0)} MHz · fs/MCR ${plan.mcrRatio!.toFixed(2)}` : ''}
        </span>
      </div>

      <svg
        className="rf-band-svg"
        viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
        role="img"
        aria-label={`RF 频带 ${plan.label} 中心 ${plan.centerMhz.toFixed(3)} MHz`}
      >
        <line
          x1={PLOT_LEFT}
          x2={PLOT_RIGHT}
          y1={AXIS_Y}
          y2={AXIS_Y}
          stroke="var(--grid-line)"
          strokeWidth={1}
        />
        {plan.bwMhz > 0 ? (
          <rect
            x={xFor(-halfCapture)}
            y={BAND_TOP}
            width={Math.max(2, plan.bwMhz * pxPerMhz)}
            height={BAND_HEIGHT}
            rx={4}
            fill="var(--rf-band-window-fill)"
            stroke="var(--rf-band-window-stroke)"
            strokeWidth={1}
          />
        ) : null}
        {fdma ? (
          <rect
            x={xFor(fdma[0])}
            y={BAND_TOP + 4}
            width={Math.max(2, (fdma[1] - fdma[0]) * pxPerMhz)}
            height={BAND_HEIGHT - 8}
            rx={3}
            fill="transparent"
            stroke="var(--accent-warning)"
            strokeDasharray="3 3"
            strokeWidth={1}
          />
        ) : null}
        <line
          x1={CENTER_X}
          x2={CENTER_X}
          y1={BAND_TOP - 6}
          y2={BAND_TOP + BAND_HEIGHT + 8}
          stroke="var(--text-muted)"
          strokeDasharray="2 3"
          strokeWidth={1}
        />
        {plan.lobes.map((lobe) => {
          const x = xFor(lobe.offsetMHz)
          const anchor = x < CENTER_X - 8 ? 'end' : x > CENTER_X + 8 ? 'start' : 'middle'
          return (
            <g key={`${lobe.label}-${lobe.offsetMHz}`}>
              <line
                x1={x}
                x2={x}
                y1={BAND_TOP}
                y2={BAND_TOP + BAND_HEIGHT}
                stroke={lobe.color}
                strokeWidth={2}
              />
              <circle cx={x} cy={BAND_TOP + BAND_HEIGHT / 2} r={3.5} fill={lobe.color} />
              <text
                x={x + (anchor === 'end' ? -6 : anchor === 'start' ? 6 : 0)}
                y={BAND_TOP - 8}
                textAnchor={anchor}
                fontSize={10}
                fontWeight={600}
                fill={lobe.color}
              >
                {lobe.label}
              </text>
              <text
                x={x + (anchor === 'end' ? -6 : anchor === 'start' ? 6 : 0)}
                y={BAND_TOP - 20}
                textAnchor={anchor}
                fontSize={9}
                fontFamily="JetBrains Mono, Cascadia Mono, Consolas, monospace"
                fill="var(--text-muted)"
              >
                {lobe.offsetMHz === 0
                  ? '0 MHz'
                  : `${lobe.offsetMHz > 0 ? '+' : ''}${lobe.offsetMHz.toFixed(3)} MHz`}
              </text>
            </g>
          )
        })}
        <text
          x={PLOT_LEFT}
          y={AXIS_Y + 15}
          fontSize={9}
          textAnchor="start"
          fontFamily="JetBrains Mono, Cascadia Mono, Consolas, monospace"
          fill="var(--text-muted)"
        >
          {(plan.centerMhz - halfSpan).toFixed(3)}
        </text>
        <text
          x={CENTER_X}
          y={AXIS_Y + 15}
          fontSize={9}
          textAnchor="middle"
          fontFamily="JetBrains Mono, Cascadia Mono, Consolas, monospace"
          fill="var(--text-muted)"
        >
          {plan.centerMhz.toFixed(3)} MHz
        </text>
        <text
          x={PLOT_RIGHT}
          y={AXIS_Y + 15}
          fontSize={9}
          textAnchor="end"
          fontFamily="JetBrains Mono, Cascadia Mono, Consolas, monospace"
          fill="var(--text-muted)"
        >
          {(plan.centerMhz + halfSpan).toFixed(3)}
        </text>
        <text x={PLOT_LEFT} y={VIEW_H - 4} fontSize={9} fill="var(--text-muted)">
          ±fs/2 = ±{halfCapture.toFixed(2)} MHz 捕获窗
        </text>
      </svg>

      <div className="rf-band-badges">
        {plan.wideband ? (
          <Tooltip title="B1I 1561.098 MHz 与 GPS L1 / GAL E1 1575.42 MHz 同频合路，共用 1568.259 MHz 中心">
            <span className="rf-badge rf-badge-wide">宽带合路 ±7.161 MHz</span>
          </Tooltip>
        ) : null}
        {plan.ionoModel === 'klobuchar' ? (
          <span className="rf-badge rf-badge-on">Klobuchar 电离层</span>
        ) : (
          <span className="rf-badge">电离层 关闭</span>
        )}
        {plan.tropoModel === 'saastamoinen' ? (
          <span className="rf-badge rf-badge-on">Saastamoinen 对流层</span>
        ) : (
          <span className="rf-badge">对流层 关闭</span>
        )}
      </div>
    </div>
  )
}
