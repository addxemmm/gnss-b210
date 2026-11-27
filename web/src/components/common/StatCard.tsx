import { Skeleton } from 'antd'
import type { ReactNode } from 'react'

export type StatCardTone = 'default' | 'primary' | 'success' | 'warning' | 'danger'

export type StatCardProps = {
  title: string
  value: ReactNode
  suffix?: string
  icon?: ReactNode
  tone?: StatCardTone
  meta?: ReactNode
  footer?: ReactNode
  loading?: boolean
}

export default function StatCard({
  title,
  value,
  suffix,
  icon,
  tone = 'default',
  meta,
  footer,
  loading = false,
}: StatCardProps) {
  return (
    <div className={`stat-card stat-card--${tone}`}>
      <div className="stat-card-head">
        <span className="stat-card-title">{title}</span>
        {icon ? <span className="stat-card-icon">{icon}</span> : null}
      </div>
      <div className="stat-card-body">
        {loading ? (
          <Skeleton active title={{ width: '65%' }} paragraph={false} />
        ) : (
          <div className="stat-card-value-row">
            <span className="stat-card-value mono-num">{value}</span>
            {suffix ? <span className="stat-card-suffix">{suffix}</span> : null}
          </div>
        )}
        {meta ? <div className="stat-card-meta">{meta}</div> : null}
      </div>
      {footer ? <div className="stat-card-footer">{footer}</div> : null}
    </div>
  )
}
