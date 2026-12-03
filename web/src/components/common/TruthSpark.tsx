import { Typography } from 'antd'
import type { TruthSample } from '../../lib/api'

const { Text } = Typography

/** Compact SVG preview of a sampled truth.csv trajectory. */
export default function TruthSpark({ truth }: { truth: TruthSample | null }) {
  if (!truth || truth.points.length < 2) return null
  const lats = truth.points.map((p) => p.lat)
  const lons = truth.points.map((p) => p.lon)
  const minLat = Math.min(...lats)
  const minLon = Math.min(...lons)
  const spanLat = Math.max(Math.max(...lats) - minLat, 1e-6)
  const spanLon = Math.max(Math.max(...lons) - minLon, 1e-6)
  const points = truth.points
    .map((p) => {
      const x = 10 + ((p.lon - minLon) / spanLon) * 260
      const y = 120 - ((p.lat - minLat) / spanLat) * 100
      return `${x.toFixed(1)},${y.toFixed(1)}`
    })
    .join(' ')
  return (
    <div className="truth-spark">
      <Text type="secondary" style={{ fontSize: 12 }}>
        真值轨迹（{truth.sampled} / {truth.total_rows} 点，sha {truth.sha256_16}）
      </Text>
      <svg viewBox="0 0 280 130" width="100%" height="130" role="img" aria-label="truth trajectory">
        <polyline points={points} fill="none" stroke="#2563eb" strokeWidth="2" />
      </svg>
    </div>
  )
}
