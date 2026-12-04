import { Typography } from 'antd'
import type { TruthSample } from '../../lib/api'
import { projectTrack, unifiedBounds, type LatLonPoint } from '../../lib/tracks'

const { Text } = Typography

const TRUTH_SINGLE = '#2563eb'
const TRUTH_MULTI = '#22c55e'
const UB482_COLOR = '#3b82f6'
const PHONE_COLOR = '#f59e0b'

type TrackPoint = Pick<TruthSample['points'][number], 'lat' | 'lon'> & Partial<LatLonPoint>

export type TruthSparkProps = {
  truth: TruthSample | null
  /** Optional UB482 trajectory (blue) overlaid on the same projection. */
  ub482Points?: TrackPoint[]
  /** Optional Mi 10 trajectory (amber) overlaid on the same projection. */
  phonePoints?: TrackPoint[]
  /** Replaces the default truth.csv caption when supplied. */
  caption?: string
}

function usable(points?: TrackPoint[]): points is TrackPoint[] {
  return Boolean(points && points.length >= 2)
}

/** Compact SVG preview of a trajectory, with optional dual-RX tracks. */
export default function TruthSpark({ truth, ub482Points, phonePoints, caption }: TruthSparkProps) {
  if (!truth || truth.points.length < 2) return null

  const hasUb = usable(ub482Points)
  const hasPhone = usable(phonePoints)
  const multi = hasUb || hasPhone

  // One bbox across every provided track: all curves share the projection.
  const bounds = unifiedBounds([truth.points, hasUb ? ub482Points : [], hasPhone ? phonePoints : []])
  if (!bounds) return null

  return (
    <div className="truth-spark">
      <Text type="secondary" style={{ fontSize: 12 }}>
        {caption ?? `真值轨迹（${truth.sampled} / ${truth.total_rows} 点，sha ${truth.sha256_16}）`}
      </Text>
      <svg
        viewBox="0 0 280 130"
        width="100%"
        height="130"
        role="img"
        aria-label={multi ? 'truth, UB482 and phone trajectories' : 'truth trajectory'}
      >
        <polyline
          points={projectTrack(truth.points, bounds)}
          fill="none"
          stroke={multi ? TRUTH_MULTI : TRUTH_SINGLE}
          strokeWidth="2"
        />
        {hasUb ? (
          <polyline
            points={projectTrack(ub482Points, bounds)}
            fill="none"
            stroke={UB482_COLOR}
            strokeWidth="1.8"
            strokeDasharray="6 3"
          />
        ) : null}
        {hasPhone ? (
          <polyline
            points={projectTrack(phonePoints, bounds)}
            fill="none"
            stroke={PHONE_COLOR}
            strokeWidth="1.8"
            strokeDasharray="2 3"
          />
        ) : null}
      </svg>
      {multi ? (
        <div className="truth-legend">
          <span>
            <i className="dot" style={{ background: TRUTH_MULTI }} />
            真值 Truth
          </span>
          {hasUb ? (
            <span>
              <i className="dot" style={{ background: UB482_COLOR }} />
              UB482
            </span>
          ) : null}
          {hasPhone ? (
            <span>
              <i className="dot" style={{ background: PHONE_COLOR }} />
              Mi 10
            </span>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}
