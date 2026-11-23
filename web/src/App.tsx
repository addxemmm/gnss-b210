import { useMemo, useState } from 'react'
import {
  ApiOutlined,
  DashboardOutlined,
  ExperimentOutlined,
  GlobalOutlined,
  PlayCircleOutlined,
  SettingOutlined,
} from '@ant-design/icons'
import { Layout, Menu, Typography } from 'antd'
import Dashboard from './pages/Dashboard'
import Scene from './pages/Scene'
import Motion from './pages/Motion'
import Gnss from './pages/Gnss'
import Ephemeris from './pages/Ephemeris'
import Jobs from './pages/Jobs'
import Settings from './pages/Settings'

const { Header, Sider, Content } = Layout
const { Text } = Typography

type PageKey =
  | 'dashboard'
  | 'scene'
  | 'motion'
  | 'gnss'
  | 'ephemeris'
  | 'jobs'
  | 'settings'

const items = [
  { key: 'dashboard', icon: <DashboardOutlined />, label: '总览' },
  { key: 'scene', icon: <GlobalOutlined />, label: '场景 / 地图' },
  { key: 'motion', icon: <PlayCircleOutlined />, label: '运动剖面' },
  { key: 'gnss', icon: <ExperimentOutlined />, label: 'GNSS 配置' },
  { key: 'ephemeris', icon: <ApiOutlined />, label: '星历' },
  { key: 'jobs', icon: <PlayCircleOutlined />, label: '任务 / 发射' },
  { key: 'settings', icon: <SettingOutlined />, label: '设置' },
]

export default function App() {
  const [page, setPage] = useState<PageKey>('dashboard')
  const title = useMemo(
    () => items.find((i) => i.key === page)?.label ?? 'GNSS-B210',
    [page],
  )

  return (
    <Layout className="app-shell">
      <Sider width={220} theme="dark" className="app-sider">
        <div className="brand">
          <span className="brand-mark">G</span>
          <div>
            <div className="brand-name">GNSS-B210</div>
            <div className="brand-sub">local simulator</div>
          </div>
        </div>
        <Menu
          theme="dark"
          mode="inline"
          selectedKeys={[page]}
          items={items}
          onClick={(e) => setPage(e.key as PageKey)}
        />
      </Sider>
      <Layout>
        <Header className="app-header">
          <Text strong>{title}</Text>
          <Text type="secondary">B210 · UHD · local only</Text>
        </Header>
        <Content className="app-content">
          {page === 'dashboard' ? (
            <Dashboard />
          ) : page === 'scene' ? (
            <Scene />
          ) : page === 'motion' ? (
            <Motion />
          ) : page === 'gnss' ? (
            <Gnss />
          ) : page === 'ephemeris' ? (
            <Ephemeris />
          ) : page === 'jobs' ? (
            <Jobs />
          ) : page === 'settings' ? (
            <Settings />
          ) : (
            <div className="placeholder">
              <Text type="secondary">{title} 将在后续里程碑实现。</Text>
            </div>
          )}
        </Content>
      </Layout>
    </Layout>
  )
}
