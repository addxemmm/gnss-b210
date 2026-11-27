import type { ReactNode } from 'react'

export type PageHeaderProps = {
  icon?: ReactNode
  title: string
  subtitle?: string
  badge?: ReactNode
  extra?: ReactNode
}

export default function PageHeader({
  icon,
  title,
  subtitle,
  badge,
  extra,
}: PageHeaderProps) {
  return (
    <div className="page-header">
      <div className="page-header-main">
        {icon ? <div className="page-header-icon">{icon}</div> : null}
        <div className="page-header-text">
          <div className="page-header-title-row">
            <h2 className="page-header-title">{title}</h2>
            {badge ? <span className="page-header-badge">{badge}</span> : null}
          </div>
          {subtitle ? <div className="page-header-sub">{subtitle}</div> : null}
        </div>
      </div>
      {extra ? <div className="page-header-extra">{extra}</div> : null}
    </div>
  )
}
