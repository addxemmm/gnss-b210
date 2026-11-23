import { useEffect, useRef } from 'react'
import * as echarts from 'echarts'

type Point = { t: number; speed_mps: number }

export default function SpeedChart({ data }: { data: Point[] }) {
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!ref.current) return
    const chart = echarts.init(ref.current)
    chart.setOption({
      grid: { left: 48, right: 16, top: 24, bottom: 32 },
      tooltip: { trigger: 'axis' },
      xAxis: {
        type: 'value',
        name: 't (s)',
        axisLabel: { formatter: (v: number) => v.toFixed(0) },
      },
      yAxis: { type: 'value', name: 'm/s' },
      series: [
        {
          type: 'line',
          showSymbol: false,
          smooth: false,
          data: data.map((p) => [p.t, Number(p.speed_mps.toFixed(3))]),
          lineStyle: { width: 2, color: '#1677ff' },
          areaStyle: { color: 'rgba(22,119,255,0.12)' },
        },
      ],
    })
    const onResize = () => chart.resize()
    window.addEventListener('resize', onResize)
    return () => {
      window.removeEventListener('resize', onResize)
      chart.dispose()
    }
  }, [data])

  return <div ref={ref} style={{ height: 280, width: '100%' }} />
}
