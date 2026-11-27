import { useEffect, useRef } from 'react'
import * as echarts from 'echarts'

export type SpeedPoint = {
  t: number
  speed_mps: number
  phase?: string
  heading_deg?: number
}

export default function SpeedChart({ data }: { data: SpeedPoint[] }) {
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const el = ref.current
    if (!el) return
    const chart = echarts.init(el)
    chart.setOption({
      grid: { left: 54, right: 24, top: 32, bottom: 38 },
      tooltip: {
        trigger: 'axis',
        backgroundColor: 'rgba(15, 23, 42, 0.92)',
        borderColor: '#1e293b',
        borderWidth: 1,
        textStyle: { color: '#f8fafc', fontSize: 12 },
        axisPointer: {
          type: 'line',
          lineStyle: { color: '#94a3b8', type: 'dashed' },
        },
        formatter: (params: unknown) => {
          const arr = Array.isArray(params) ? params : [params]
          const first = arr[0] as { dataIndex?: number } | undefined
          const pt = typeof first?.dataIndex === 'number' ? data[first.dataIndex] : undefined
          if (!pt) return ''
          const kmh = pt.speed_mps * 3.6
          const rows = [
            '<div style="font-variant-numeric:tabular-nums;line-height:1.6">',
            `<div style="font-weight:600;margin-bottom:2px;color:#93c5fd">t = ${pt.t.toFixed(1)} s</div>`,
            `<div>速度：<b>${pt.speed_mps.toFixed(2)} m/s</b> <span style="color:#cbd5e1">(${kmh.toFixed(1)} km/h)</span></div>`,
          ]
          if (pt.phase) {
            rows.push(`<div>阶段：<b>${pt.phase}</b></div>`)
          }
          if (typeof pt.heading_deg === 'number' && Number.isFinite(pt.heading_deg)) {
            rows.push(`<div>航向：<b>${pt.heading_deg.toFixed(1)}°</b></div>`)
          }
          rows.push('</div>')
          return rows.join('')
        },
      },
      xAxis: {
        type: 'value',
        name: 't (s)',
        nameLocation: 'end',
        nameTextStyle: { color: '#64748b', fontSize: 11 },
        axisLine: { lineStyle: { color: '#cbd5e1' } },
        axisTick: { show: false },
        splitLine: { show: true, lineStyle: { type: 'dashed', color: '#e2e8f0' } },
        axisLabel: {
          color: '#64748b',
          fontSize: 11,
          formatter: (v: number) => v.toFixed(0),
        },
      },
      yAxis: {
        type: 'value',
        name: 'm/s',
        nameTextStyle: { color: '#64748b', fontSize: 11 },
        axisLine: { show: false },
        axisTick: { show: false },
        splitLine: { lineStyle: { type: 'dashed', color: '#e2e8f0' } },
        axisLabel: { color: '#64748b', fontSize: 11 },
      },
      series: [
        {
          type: 'line',
          showSymbol: false,
          symbolSize: 6,
          smooth: false,
          data: data.map((p) => [p.t, Number(p.speed_mps.toFixed(3))]),
          itemStyle: { color: '#2563eb' },
          lineStyle: { width: 2.5, color: '#2563eb' },
          areaStyle: {
            color: new echarts.graphic.LinearGradient(0, 0, 0, 1, [
              { offset: 0, color: 'rgba(37, 99, 235, 0.24)' },
              { offset: 1, color: 'rgba(37, 99, 235, 0.02)' },
            ]),
          },
        },
      ],
    })

    const onResize = () => chart.resize()
    window.addEventListener('resize', onResize)
    const ro =
      typeof ResizeObserver !== 'undefined' ? new ResizeObserver(() => chart.resize()) : null
    ro?.observe(el)

    return () => {
      ro?.disconnect()
      window.removeEventListener('resize', onResize)
      chart.dispose()
    }
  }, [data])

  return <div ref={ref} style={{ height: 300, width: '100%' }} />
}
