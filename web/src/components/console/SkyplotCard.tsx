import { useEffect, useMemo, useRef, useState } from 'react'
import { Tag } from 'antd'
import { getBenchSkyplot, type SkyplotResponse, type SkyplotSatellite } from '../../lib/api'
import type { IonoModel, TropoModel } from '../../lib/api'
import RfBandBar from './RfBandBar'

export type SkyplotCardProps = {
  signal: string
  freqHz: number
  fsHz: number
  mcrHz?: number | null
  ionoModel?: IonoModel
  tropoModel?: TropoModel
  sessionId?: string | null
  running?: boolean
}

type ConstellationKey = 'GPS' | 'BeiDou' | 'Galileo' | 'GLONASS' | 'QZSS' | 'OTHER'

const CONSTELLATION_META: Record<ConstellationKey, { color: string; label: string }> = {
  GPS: { color: '#38bdf8', label: 'GPS' },
  BeiDou: { color: '#10b981', label: 'BDS' },
  Galileo: { color: '#a78bfa', label: 'GAL' },
  GLONASS: { color: '#f59e0b', label: 'GLO' },
  QZSS: { color: '#f472b6', label: 'QZS' },
  OTHER: { color: '#94a3b8', label: '其他' },
}

type SatPoint = {
  key: string
  label: string
  constellation: ConstellationKey
  azimuth: number
  elevation: number
  cn0: number | null
  doppler: number | null
  pilot: boolean
}

function constellationOf(raw?: string): ConstellationKey {
  const value = (raw ?? '').toUpperCase()
  if (value.includes('BDS') || value.includes('BEIDOU') || value.includes('北斗')) return 'BeiDou'
  if (value.includes('GAL')) return 'Galileo'
  if (value.includes('GLO')) return 'GLONASS'
  if (value.includes('QZS') || value.includes('QZSS')) return 'QZSS'
  if (value.includes('GPS') || value.includes('NAVSTAR')) return 'GPS'
  return 'OTHER'
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value))
}

function normalizeSatellites(rows: SkyplotSatellite[] | undefined): SatPoint[] {
  if (!rows?.length) return []
  return rows.flatMap((row, index) => {
    const azimuth = row.az_deg ?? row.az
    const elevation = row.el_deg ?? row.el
    if (typeof azimuth !== 'number' || typeof elevation !== 'number') return []
    const constellation = constellationOf(row.system ?? row.constellation)
    const label =
      row.prn != null
        ? `${constellation === 'OTHER' ? 'S' : CONSTELLATION_META[constellation].label}${row.prn}`
        : `SAT${index + 1}`
    return [
      {
        key: `${label}-${index}`,
        label,
        constellation,
        azimuth: clamp(azimuth, 0, 360),
        elevation: clamp(elevation, 0, 90),
        cn0: row.cn0_dbhz ?? row.cn0 ?? null,
        doppler: row.doppler_hz ?? row.doppler ?? null,
        pilot: Boolean(row.is_pilot ?? row.pilot),
      },
    ]
  })
}

const SIZE = 320
const CENTER = SIZE / 2
const RADIUS = 126
const RING_ELEVATIONS = [0, 30, 60, 90]

/** Polar skyplot + C/N0 telemetry, polled while the tab is mounted. */
export default function SkyplotCard({
  signal,
  freqHz,
  fsHz,
  mcrHz,
  ionoModel = 'off',
  tropoModel = 'off',
  sessionId,
  running = false,
}: SkyplotCardProps) {
  const [rows, setRows] = useState<SkyplotSatellite[]>([])
  const [doc, setDoc] = useState<SkyplotResponse | null>(null)
  const [status, setStatus] = useState<'loading' | 'ready' | 'idle' | 'error'>('loading')
  const [message, setMessage] = useState<string | null>(null)
  const [hovered, setHovered] = useState<SatPoint | null>(null)
  const alive = useRef(true)

  useEffect(() => {
    alive.current = true
    let cancelled = false

    const load = async () => {
      if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return
      try {
        const next = await getBenchSkyplot()
        if (cancelled || !alive.current) return
        const sats = next.satellites ?? []
        setDoc(next)
        setRows(sats)
        setMessage(next.message ?? null)
        setStatus(next.available === false ? 'idle' : sats.length ? 'ready' : 'idle')
      } catch (err) {
        if (cancelled || !alive.current) return
        setDoc(null)
        setRows([])
        setMessage(err instanceof Error ? err.message : '星空数据不可用')
        setStatus('error')
      }
    }

    void load()
    const timer = window.setInterval(() => void load(), 3000)
    return () => {
      cancelled = true
      alive.current = false
      window.clearInterval(timer)
    }
  }, [sessionId])

  const satellites = useMemo(() => normalizeSatellites(rows), [rows])
  const counts = useMemo(() => {
    const acc = new Map<ConstellationKey, number>()
    for (const sat of satellites) acc.set(sat.constellation, (acc.get(sat.constellation) ?? 0) + 1)
    return [...acc.entries()].sort((a, b) => b[1] - a[1])
  }, [satellites])

  const toX = (az: number, el: number) =>
    CENTER + RADIUS * (1 - el / 90) * Math.sin((az * Math.PI) / 180)
  const toY = (az: number, el: number) =>
    CENTER - RADIUS * (1 - el / 90) * Math.cos((az * Math.PI) / 180)

  // The manifest is what actually went on the air; console state is the fallback
  // for a session that has not written a manifest yet.
  const bandFreqHz = doc?.rf_freq_hz && doc.rf_freq_hz > 0 ? doc.rf_freq_hz : freqHz
  const bandFsHz = doc?.sample_rate_hz && doc.sample_rate_hz > 0 ? doc.sample_rate_hz : fsHz
  const bandSignal = doc?.signal || signal
  const manifestIono = doc?.atmosphere?.iono_model
  const manifestTropo = doc?.atmosphere?.tropo_model
  const bandIono: IonoModel = manifestIono === 'klobuchar' ? 'klobuchar' : manifestIono === 'off' ? 'off' : ionoModel
  const bandTropo: TropoModel =
    manifestTropo === 'saastamoinen' ? 'saastamoinen' : manifestTropo === 'off' ? 'off' : tropoModel

  return (
    <div className="side-tab-body skyplot-card">
      <RfBandBar
        signal={bandSignal}
        freqHz={bandFreqHz}
        fsHz={bandFsHz}
        mcrHz={mcrHz}
        ionoModel={bandIono}
        tropoModel={bandTropo}
      />

      <div className="sky-toolbar">
        <span className="sky-title">
          星空 · C/N0
          {running ? <span className="live-dot" aria-hidden /> : null}
        </span>
        <span className="sky-count mono-num">{satellites.length} 星</span>
      </div>

      <div className="sky-plot-wrap">
        <svg
          className="sky-plot"
          viewBox={`0 0 ${SIZE} ${SIZE}`}
          role="img"
          aria-label={`天顶极坐标星空图，${satellites.length} 颗卫星`}
        >
          {RING_ELEVATIONS.map((el) => (
            <g key={el}>
              <circle
                cx={CENTER}
                cy={CENTER}
                r={(RADIUS * (90 - el)) / 90}
                fill="none"
                stroke="var(--grid-line)"
                strokeWidth={1}
              />
              <text
                x={CENTER + 3}
                y={CENTER - (RADIUS * (90 - el)) / 90 + 10}
                fontSize={8.5}
                fill="var(--text-muted)"
              >
                {el}°
              </text>
            </g>
          ))}
          <line
            x1={CENTER - RADIUS}
            x2={CENTER + RADIUS}
            y1={CENTER}
            y2={CENTER}
            stroke="var(--grid-line)"
            strokeWidth={1}
          />
          <line
            x1={CENTER}
            x2={CENTER}
            y1={CENTER - RADIUS}
            y2={CENTER + RADIUS}
            stroke="var(--grid-line)"
            strokeWidth={1}
          />
          {[
            { label: 'N', x: CENTER, y: CENTER - RADIUS - 6 },
            { label: 'E', x: CENTER + RADIUS + 8, y: CENTER + 4 },
            { label: 'S', x: CENTER, y: CENTER + RADIUS + 14 },
            { label: 'W', x: CENTER - RADIUS - 8, y: CENTER + 4 },
          ].map((tick) => (
            <text
              key={tick.label}
              x={tick.x}
              y={tick.y}
              textAnchor="middle"
              fontSize={11}
              fontWeight={700}
              fill="var(--text-secondary)"
            >
              {tick.label}
            </text>
          ))}
          {satellites.map((sat) => {
            const meta = CONSTELLATION_META[sat.constellation]
            const radius = sat.cn0 != null ? 3 + clamp((sat.cn0 - 25) / 30, 0, 1) * 3 : 4
            return (
              <g
                key={sat.key}
                className="sky-node"
                onMouseEnter={() => setHovered(sat)}
                onMouseLeave={() => setHovered((cur) => (cur?.key === sat.key ? null : cur))}
              >
                <circle
                  cx={toX(sat.azimuth, sat.elevation)}
                  cy={toY(sat.azimuth, sat.elevation)}
                  r={radius + 4}
                  fill="transparent"
                />
                <circle
                  cx={toX(sat.azimuth, sat.elevation)}
                  cy={toY(sat.azimuth, sat.elevation)}
                  r={radius}
                  fill={meta.color}
                  fillOpacity={sat.pilot ? 0.45 : 0.95}
                  stroke={sat.pilot ? meta.color : 'var(--bg-card)'}
                  strokeWidth={sat.pilot ? 1.2 : 1}
                  strokeDasharray={sat.pilot ? '2 2' : undefined}
                />
              </g>
            )
          })}
          {!satellites.length ? (
            <text
              x={CENTER}
              y={CENTER + 4}
              textAnchor="middle"
              fontSize={11}
              fill="var(--text-muted)"
            >
              {status === 'loading' ? '扫描中…' : '待机 · 暂无可见星'}
            </text>
          ) : null}
        </svg>

        <div className="sky-detail">
          {hovered ? (
            <>
              <div className="sky-detail-name" style={{ color: CONSTELLATION_META[hovered.constellation].color }}>
                {hovered.label}
              </div>
              <div className="sky-detail-grid mono-num">
                <span>EL</span>
                <b>{hovered.elevation.toFixed(1)}°</b>
                <span>AZ</span>
                <b>{hovered.azimuth.toFixed(1)}°</b>
                <span>C/N0</span>
                <b>{hovered.cn0 != null ? `${hovered.cn0.toFixed(1)} dB-Hz` : '--'}</b>
                <span>DOP</span>
                <b>{hovered.doppler != null ? `${Math.round(hovered.doppler)} Hz` : '--'}</b>
              </div>
            </>
          ) : (
            <div className="sky-detail-hint">
              悬停卫星查看 PRN / 仰角 / 方位角 / C/N0 / 多普勒
            </div>
          )}
        </div>
      </div>

      <div className="sky-pills">
        {counts.length ? (
          counts.map(([key, count]) => (
            <Tag
              key={key}
              className="mono-num sky-pill"
              color={CONSTELLATION_META[key].color}
              style={{ color: '#0b1120', fontWeight: 600 }}
            >
              {CONSTELLATION_META[key].label} {count}
            </Tag>
          ))
        ) : (
          <span className="sky-empty">
            {status === 'error'
              ? `星空接口不可用：${message ?? '未知错误'}`
              : status === 'idle'
                ? '启动任务后，将由历元星历计算可见星并绘制星空'
                : '等待星空数据…'}
          </span>
        )}
      </div>
    </div>
  )
}
