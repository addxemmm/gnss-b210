import { useEffect, useId, useMemo, useRef, useState, type PointerEvent } from 'react'
import {
  SPEED_CHART_HEIGHT,
  buildSpeedChartGeometry,
  findNearestPointIndex,
  formatSpeedTooltip,
  type SpeedPoint,
} from '../lib/speedChart'

export type { SpeedPoint }

const ACCENT = 'var(--accent-primary, #2563eb)'
const GRID = 'var(--grid-line, #cbd5e1)'
const MUTED = 'var(--text-muted, #64748b)'
const BORDER = 'var(--border-subtle, #e2e8f0)'

export default function SpeedChart({ data }: { data: SpeedPoint[] }) {
  const wrapRef = useRef<HTMLDivElement>(null)
  const gradientId = useId()
  const [width, setWidth] = useState(640)
  const [hoverIndex, setHoverIndex] = useState<number | null>(null)
  const height = SPEED_CHART_HEIGHT

  useEffect(() => {
    const el = wrapRef.current
    if (!el) return
    const measure = () => {
      const next = el.clientWidth
      if (next > 0) setWidth(next)
    }
    measure()
    if (typeof ResizeObserver === 'undefined') {
      window.addEventListener('resize', measure)
      return () => window.removeEventListener('resize', measure)
    }
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  const geometry = useMemo(
    () => buildSpeedChartGeometry(data, width, height),
    [data, width, height],
  )

  useEffect(() => {
    setHoverIndex(null)
  }, [data])

  const hoverPoint =
    hoverIndex === null
      ? null
      : geometry.points.find((point) => point.index === hoverIndex) ?? null
  const tooltip = hoverPoint ? formatSpeedTooltip(hoverPoint.point) : null

  const handlePointer = (event: PointerEvent<SVGSVGElement>) => {
    const svg = event.currentTarget
    const rect = svg.getBoundingClientRect()
    if (!rect.width || !geometry.points.length) return
    const x = ((event.clientX - rect.left) / rect.width) * width
    if (x < geometry.plot.x || x > geometry.plot.right) {
      setHoverIndex(null)
      return
    }
    const pos = findNearestPointIndex(geometry.points, x)
    if (pos < 0) {
      setHoverIndex(null)
      return
    }
    setHoverIndex(geometry.points[pos].index)
  }

  const { plot } = geometry
  const tipLeft = hoverPoint
    ? Math.min(Math.max(hoverPoint.x, 104), Math.max(104, width - 104))
    : 0
  const tipAbove = hoverPoint ? hoverPoint.y > 118 : false

  return (
    <div
      ref={wrapRef}
      style={{
        position: 'relative',
        width: '100%',
        height,
        userSelect: 'none',
      }}
    >
      <svg
        width={width}
        height={height}
        viewBox={`0 0 ${geometry.width} ${geometry.height}`}
        role="img"
        aria-label="速度曲线"
        style={{
          display: 'block',
          width: '100%',
          height,
          fontVariantNumeric: 'tabular-nums',
          touchAction: 'pan-y',
        }}
        onPointerMove={handlePointer}
        onPointerDown={handlePointer}
        onPointerLeave={() => setHoverIndex(null)}
      >
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={ACCENT} stopOpacity={0.24} />
            <stop offset="100%" stopColor={ACCENT} stopOpacity={0.02} />
          </linearGradient>
        </defs>

        {/* dashed gridlines */}
        {geometry.yTicks.map((tick) => (
          <line
            key={`gy-${tick.value}`}
            x1={plot.x}
            x2={plot.right}
            y1={tick.pos}
            y2={tick.pos}
            stroke={GRID}
            strokeOpacity={0.55}
            strokeDasharray="4 4"
          />
        ))}
        {geometry.xTicks.map((tick) => (
          <line
            key={`gx-${tick.value}`}
            x1={tick.pos}
            x2={tick.pos}
            y1={plot.y}
            y2={plot.bottom}
            stroke={GRID}
            strokeOpacity={0.35}
            strokeDasharray="4 4"
          />
        ))}
        <line
          x1={plot.x}
          x2={plot.right}
          y1={plot.bottom}
          y2={plot.bottom}
          stroke={BORDER}
          strokeWidth={1}
        />

        {/* y axis labels + ticks + name */}
        {geometry.yTicks.map((tick) => (
          <g key={`ty-${tick.value}`}>
            <line
              x1={plot.x - 4}
              x2={plot.x}
              y1={tick.pos}
              y2={tick.pos}
              stroke={BORDER}
              strokeWidth={1}
            />
            <text
              x={plot.x - 8}
              y={tick.pos}
              textAnchor="end"
              dominantBaseline="middle"
              fontSize={11}
              fill={MUTED}
            >
              {tick.label}
            </text>
          </g>
        ))}
        <text x={plot.x - 8} y={16} textAnchor="end" fontSize={11} fill={MUTED}>
          m/s
        </text>

        {/* x axis labels + name */}
        {geometry.xTicks.map((tick) => (
          <text
            key={`tx-${tick.value}`}
            x={tick.pos}
            y={plot.bottom + 16}
            textAnchor="middle"
            fontSize={11}
            fill={MUTED}
          >
            {tick.label}
          </text>
        ))}
        <text x={plot.right} y={height - 6} textAnchor="end" fontSize={11} fill={MUTED}>
          t (s)
        </text>

        {/* gradient area fill + line */}
        {geometry.areaPath ? <path d={geometry.areaPath} fill={`url(#${gradientId})`} /> : null}
        {geometry.linePath ? (
          <path
            d={geometry.linePath}
            fill="none"
            stroke={ACCENT}
            strokeWidth={2.5}
            strokeLinejoin="round"
            strokeLinecap="round"
          />
        ) : null}
        {geometry.points.length === 1 ? (
          <circle
            cx={geometry.points[0].x}
            cy={geometry.points[0].y}
            r={3}
            fill={ACCENT}
          />
        ) : null}

        {/* hover crosshair + active marker */}
        {hoverPoint ? (
          <g pointerEvents="none">
            <line
              x1={hoverPoint.x}
              x2={hoverPoint.x}
              y1={plot.y}
              y2={plot.bottom}
              stroke={MUTED}
              strokeDasharray="4 4"
              strokeWidth={1}
            />
            <line
              x1={plot.x}
              x2={plot.right}
              y1={hoverPoint.y}
              y2={hoverPoint.y}
              stroke={MUTED}
              strokeDasharray="4 4"
              strokeWidth={1}
              strokeOpacity={0.55}
            />
            <circle
              cx={hoverPoint.x}
              cy={hoverPoint.y}
              r={4.5}
              fill={ACCENT}
              stroke="var(--bg-card, #ffffff)"
              strokeWidth={2}
            />
          </g>
        ) : null}

        {!data.length ? (
          <text
            x={plot.x + plot.width / 2}
            y={plot.y + plot.height / 2}
            textAnchor="middle"
            fontSize={12}
            fill={MUTED}
          >
            暂无数据
          </text>
        ) : null}
      </svg>

      {hoverPoint && tooltip ? (
        <div
          style={{
            position: 'absolute',
            left: tipLeft,
            top: hoverPoint.y + (tipAbove ? -12 : 12),
            transform: tipAbove ? 'translate(-50%, -100%)' : 'translate(-50%, 0)',
            pointerEvents: 'none',
            minWidth: 172,
            padding: '8px 12px',
            borderRadius: 8,
            border: `1px solid ${BORDER}`,
            background: 'var(--bg-elevated, #ffffff)',
            color: 'var(--text-primary, #0f172a)',
            boxShadow: '0 6px 18px rgba(15, 23, 42, 0.18)',
            fontSize: 12,
            lineHeight: 1.6,
            fontVariantNumeric: 'tabular-nums',
            whiteSpace: 'nowrap',
            zIndex: 5,
          }}
        >
          <div style={{ fontWeight: 600, color: ACCENT, marginBottom: 2 }}>
            {tooltip.title}
          </div>
          {tooltip.rows.map((row) => (
            <div key={row.label}>
              {row.label}：<b>{row.value}</b>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  )
}
