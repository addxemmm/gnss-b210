import { useMemo } from 'react'
import {
  ApiOutlined,
  DashboardOutlined,
  DatabaseOutlined,
  ExperimentOutlined,
  GlobalOutlined,
  PlayCircleOutlined,
  SettingOutlined,
  ThunderboltOutlined,
} from '@ant-design/icons'
import { Layout, Menu, Typography } from 'antd'
import Console from './pages/Console'
import Dashboard from './pages/Dashboard'
import Scene from './pages/Scene'
import Motion from './pages/Motion'
import Gnss from './pages/Gnss'
import Ephemeris from './pages/Ephemeris'
import Jobs from './pages/Jobs'
import Settings from './pages/Settings'
import Storage from './pages/Storage'
import { useAppStore, type PageKey } from './store/appStore'

const { Header, Sider, Content } = Layout
const { Text } = Typography

const items = [
  { key: 'console', icon: <ThunderboltOutlined />, label: '任务台' },
  { type: 'group' as const, label: '监控', children: [
    { key: 'dashboard', icon: <DashboardOutlined />, label: '设备状态' },
    { key: 'jobs', icon: <PlayCircleOutlined />, label: '任务 / 发射' },
    { key: 'storage', icon: <DatabaseOutlined />, label: '存储 / 清理' },
  ] },
  { type: 'group' as const, label: '高级配置', children: [
    { key: 'scene', icon: <GlobalOutlined />, label: '场景 / 地图' },
    { key: 'motion', icon: <PlayCircleOutlined />, label: '运动剖面' },
    { key: 'gnss', icon: <ExperimentOutlined />, label: 'GNSS 配置' },
    { key: 'ephemeris', icon: <ApiOutlined />, label: '星历' },
    { key: 'settings', icon: <SettingOutlined />, label: '设置' },
  ] },
]

const flatItems = items.flatMap((i) =>
  'children' in i && i.children ? i.children : [i],
)

export default function App() {
  const page = useAppStore((s) => s.page)
  const setPage = useAppStore((s) => s.setPage)
  const title = useMemo(
    () => flatItems.find((i) => i.key === page)?.label ?? 'GNSS-B210',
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
          {page === 'console' ? (
            <Console />
          ) : page === 'dashboard' ? (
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
          ) : page === 'storage' ? (
            <Storage />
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
