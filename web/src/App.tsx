import { lazy, Suspense, useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  ApiOutlined,
  DashboardOutlined,
  DatabaseOutlined,
  ExperimentOutlined,
  GlobalOutlined,
  HddOutlined,
  LineChartOutlined,
  MenuFoldOutlined,
  MenuUnfoldOutlined,
  MoonOutlined,
  PoweroffOutlined,
  SettingOutlined,
  SunOutlined,
  ThunderboltOutlined,
  UnorderedListOutlined,
  UsbOutlined,
} from '@ant-design/icons'
import { App as AntApp, Button, Layout, Menu, Modal, Spin, Tag, Tooltip, type MenuProps } from 'antd'
import Console from './pages/Console'

const Dashboard = lazy(() => import('./pages/Dashboard'))
const Scene = lazy(() => import('./pages/Scene'))
const Motion = lazy(() => import('./pages/Motion'))
const Gnss = lazy(() => import('./pages/Gnss'))
const Ephemeris = lazy(() => import('./pages/Ephemeris'))
const Jobs = lazy(() => import('./pages/Jobs'))
const Settings = lazy(() => import('./pages/Settings'))
const Storage = lazy(() => import('./pages/Storage'))
import {
  getBenchPreflight,
  stopQuickSim,
  type BenchPreflight,
} from './lib/api'
import { QUICK_STATE_META } from './lib/format'
import { useAppStore, type PageKey } from './store/appStore'

const { Header, Sider, Content } = Layout

type PageMeta = {
  key: PageKey
  label: string
  subtitle: string
  icon: ReactNode
}

const PAGE_META: Record<PageKey, PageMeta> = {
  console: {
    key: 'console',
    label: '任务台',
    subtitle: '地图选点、路线规划与多星座实时发射控制',
    icon: <ThunderboltOutlined />,
  },
  scene: {
    key: 'scene',
    label: '场景与路线',
    subtitle: '坐标点管理、路线检索与场景导入控制台',
    icon: <GlobalOutlined />,
  },
  motion: {
    key: 'motion',
    label: '运动剖面',
    subtitle: '速度、加速度曲线预览与轨迹动力学验证',
    icon: <LineChartOutlined />,
  },
  gnss: {
    key: 'gnss',
    label: '信号与离线生成',
    subtitle: '多星座频段参数配置与离线 IQ 基带生成',
    icon: <ExperimentOutlined />,
  },
  ephemeris: {
    key: 'ephemeris',
    label: '星历库',
    subtitle: 'RINEX 广播星历上传、自动拉取与有效期检查',
    icon: <ApiOutlined />,
  },
  dashboard: {
    key: 'dashboard',
    label: '设备健康',
    subtitle: 'USRP B210 硬件链路、FPGA 校验与时钟状态',
    icon: <DashboardOutlined />,
  },
  jobs: {
    key: 'jobs',
    label: '任务管理',
    subtitle: '生成与发射任务队列、日志追踪及产物管理',
    icon: <UnorderedListOutlined />,
  },
  storage: {
    key: 'storage',
    label: '存储与清理',
    subtitle: '磁盘与共享内存占用分析、自动清理策略',
    icon: <DatabaseOutlined />,
  },
  settings: {
    key: 'settings',
    label: '系统设置',
    subtitle: '时区显示、服务端配置与界面偏好',
    icon: <SettingOutlined />,
  },
}

const menuItems: MenuProps['items'] = [
  {
    type: 'group',
    label: '实时控制台',
    children: [
      { key: 'console', icon: <ThunderboltOutlined />, label: '任务台' },
    ],
  },
  {
    type: 'group',
    label: '场景与信号工坊',
    children: [
      { key: 'scene', icon: <GlobalOutlined />, label: '场景与路线' },
      { key: 'motion', icon: <LineChartOutlined />, label: '运动剖面' },
      { key: 'gnss', icon: <ExperimentOutlined />, label: '信号与离线生成' },
      { key: 'ephemeris', icon: <ApiOutlined />, label: '星历库' },
    ],
  },
  {
    type: 'group',
    label: '任务与实测资产',
    children: [
      { key: 'jobs', icon: <UnorderedListOutlined />, label: '任务管理' },
      { key: 'storage', icon: <DatabaseOutlined />, label: '存储与清理' },
    ],
  },
  {
    type: 'group',
    label: '系统与运维',
    children: [
      { key: 'dashboard', icon: <DashboardOutlined />, label: '设备健康' },
      { key: 'settings', icon: <SettingOutlined />, label: '系统设置' },
    ],
  },
]

const ACTIVE_TX_STATES = new Set(['queued', 'generating', 'starting_tx', 'transmitting'])

export default function App() {
  const { message } = AntApp.useApp()
  const page = useAppStore((s) => s.page)
  const setPage = useAppStore((s) => s.setPage)
  const themeMode = useAppStore((s) => s.themeMode)
  const toggleThemeMode = useAppStore((s) => s.toggleThemeMode)
  const siderCollapsed = useAppStore((s) => s.siderCollapsed)
  const setSiderCollapsed = useAppStore((s) => s.setSiderCollapsed)
  const quickStatus = useAppStore((s) => s.quickStatus)
  const refreshQuickStatus = useAppStore((s) => s.refreshQuickStatus)
  const [stoppingTx, setStoppingTx] = useState(false)
  const [bench, setBench] = useState<BenchPreflight | null>(null)
  const [benchOpen, setBenchOpen] = useState(false)
  const [benchLoading, setBenchLoading] = useState(false)

  useEffect(() => {
    void refreshQuickStatus()
    const timer = window.setInterval(() => {
      void refreshQuickStatus()
    }, 2500)
    return () => window.clearInterval(timer)
  }, [refreshQuickStatus])

  // Hardware safety strip: a slow preflight poll, silent on transient errors.
  useEffect(() => {
    let cancelled = false
    const load = async () => {
      try {
        const doc = await getBenchPreflight()
        if (!cancelled) setBench(doc)
      } catch {
        // Keep the last known strip state instead of flashing red on a blip.
      }
    }
    void load()
    const timer = window.setInterval(() => void load(), 15_000)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [])

  const currentMeta = useMemo(() => PAGE_META[page] ?? PAGE_META.console, [page])

  const device = quickStatus?.device
  const session = quickStatus?.session
  const isTxActive = Boolean(session && ACTIVE_TX_STATES.has(session.state))
  const txMeta = session ? (QUICK_STATE_META[session.state] ?? QUICK_STATE_META.idle) : null
  const diskFreeGb = quickStatus?.disk_free_gb
  const shmFreeGb = quickStatus?.shm_free_gb

  const checkById = (id: string) => bench?.checks.find((c) => c.id === id)
  const fpgaCheck = checkById('fpga_md5')
  const fpgaOk: boolean | null = fpgaCheck ? fpgaCheck.ok : device ? device.fpga_ok : null
  const usb3Check = checkById('usb3_5000m') ?? bench?.checks.find((c) => c.id.includes('usb3'))
  const usb3Ok: boolean | null = usb3Check?.ok ?? null
  const shmCheck = checkById('shm_free')
  const shmFromCheck = shmCheck ? Number.parseFloat(/free\s+([\d.]+)\s+GB/.exec(shmCheck.detail)?.[1] ?? '') : NaN
  const shmDisplayGb = typeof shmFreeGb === 'number' ? shmFreeGb : Number.isFinite(shmFromCheck) ? shmFromCheck : null

  const runBenchPreflight = async () => {
    setBenchLoading(true)
    try {
      const doc = await getBenchPreflight()
      setBench(doc)
      setBenchOpen(true)
    } catch (err) {
      message.error(err instanceof Error ? err.message : '台架体检失败')
    } finally {
      setBenchLoading(false)
    }
  }

  const handleStopTx = async () => {
    setStoppingTx(true)
    try {
      await stopQuickSim(session?.id ?? null)
      message.success('已发送停止信号')
      await refreshQuickStatus()
    } catch (err) {
      message.error(err instanceof Error ? err.message : '停止失败')
    } finally {
      setStoppingTx(false)
    }
  }

  // Global emergency stop: Ctrl/Cmd+Shift+X only acts while a TX is live.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || !e.shiftKey) return
      if (e.key.toLowerCase() !== 'x') return
      if (!isTxActive || stoppingTx) return
      e.preventDefault()
      void handleStopTx()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [isTxActive, stoppingTx, session?.id])

  return (
    <Layout className="app-shell">
      <Sider
        width={228}
        collapsedWidth={68}
        collapsed={siderCollapsed}
        onCollapse={setSiderCollapsed}
        breakpoint="lg"
        trigger={null}
        theme="dark"
        className="app-sider"
      >
        <div
          className={`brand ${siderCollapsed ? 'brand-collapsed' : ''}`}
          onClick={() => setPage('console')}
          role="button"
          tabIndex={0}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') setPage('console')
          }}
        >
          <span className="brand-mark">G</span>
          {!siderCollapsed && (
            <div className="brand-text">
              <div className="brand-name">GNSS-B210</div>
              <div className="brand-sub">RF Simulator</div>
            </div>
          )}
        </div>
        <Menu
          theme="dark"
          mode="inline"
          selectedKeys={[page]}
          items={menuItems}
          onClick={(e) => setPage(e.key as PageKey)}
        />
      </Sider>

      <Layout className="app-main-layout">
        <Header className="app-header">
          <div className="app-header-left">
            <Button
              type="text"
              size="small"
              className="sider-toggle-btn"
              icon={siderCollapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />}
              onClick={() => setSiderCollapsed(!siderCollapsed)}
              aria-label={siderCollapsed ? '展开导航栏' : '收起导航栏'}
            />
            <div className="header-page-meta">
              <span className="header-page-icon">{currentMeta.icon}</span>
              <div className="header-page-titles">
                <span className="header-page-title">{currentMeta.label}</span>
                <span className="header-page-sub">{currentMeta.subtitle}</span>
              </div>
            </div>
          </div>

          <div className="app-header-right">
            <div className="hw-strip" role="status" aria-label="硬件安全光带">
              <Tooltip title={fpgaOk === null ? 'FPGA 校验状态未知' : fpgaOk ? 'BlackSDR FPGA 镜像 MD5 校验通过' : 'FPGA MD5 异常：禁止发射，检查 /usr/share/uhd/images/usrp_b210_fpga.bin'}>
                <button
                  type="button"
                  className={`hw-pill ${fpgaOk === null ? 'hw-pill-muted' : fpgaOk ? 'hw-pill-ok' : 'hw-pill-bad'}`}
                  onClick={() => setPage('dashboard')}
                >
                  <span className="hw-led" />
                  <span className="hw-key">FPGA</span>
                </button>
              </Tooltip>
              <Tooltip title={usb3Ok === null ? '后端未提供 USB3 速率检查' : usb3Ok ? 'USB3 链路 5000M，满足 20–25 Msps 流式发射' : 'USB3 链路仅 480M：高速流会 underflow，检查线缆与端口'}>
                <button
                  type="button"
                  className={`hw-pill ${usb3Ok === null ? 'hw-pill-muted' : usb3Ok ? 'hw-pill-ok' : 'hw-pill-bad'}`}
                  onClick={() => setPage('dashboard')}
                >
                  <span className="hw-led" />
                  <span className="hw-key">USB3</span>
                  <b className="mono-num">{usb3Ok === null ? '--' : usb3Ok ? '5000M' : '480M'}</b>
                </button>
              </Tooltip>
              <Tooltip
                title={
                  shmDisplayGb == null
                    ? '/dev/shm 不可用（非 Linux 主机或未挂载）'
                    : shmDisplayGb < 13
                      ? '/dev/shm 不足 13 GB：10/20.46/25 Msps 高速流将回落磁盘 tmp/ 并可能 underflow'
                      : '/dev/shm 余量充足，可持续流式发射'
                }
              >
                <button
                  type="button"
                  className={`hw-pill ${shmDisplayGb == null ? 'hw-pill-muted' : shmDisplayGb < 13 ? 'hw-pill-warn' : 'hw-pill-ok'}`}
                  onClick={() => setPage('storage')}
                >
                  <span className="hw-led" />
                  <span className="hw-key">SHM</span>
                  <b className="mono-num">{shmDisplayGb == null ? '--' : `${shmDisplayGb.toFixed(1)}G`}</b>
                </button>
              </Tooltip>
              {isTxActive && session ? (
                <button
                  type="button"
                  className="hw-pill hw-pill-tx"
                  onClick={() => setPage('console')}
                  title="正在发射/生成：点击回到任务台"
                >
                  <span className="tx-pulse-dot" />
                  <span className="hw-key">TX</span>
                  <b className="mono-num hw-tx-state">{txMeta?.text ?? session.state}</b>
                </button>
              ) : (
                <Tooltip title={quickStatus?.tx_allowed ? '允许实时 RF 发射' : '仅离线生成基带，禁止 RF 发射'}>
                  <button
                    type="button"
                    className={`hw-pill ${!quickStatus ? 'hw-pill-muted' : quickStatus.tx_allowed ? 'hw-pill-ok' : 'hw-pill-warn'}`}
                    onClick={() => setPage('console')}
                  >
                    <span className="hw-led" />
                    <span className="hw-key">TX</span>
                    <b className="mono-num">{!quickStatus ? '--' : quickStatus.tx_allowed ? 'ARMED' : 'DRY'}</b>
                  </button>
                </Tooltip>
              )}
            </div>

            <Tooltip title="查看设备健康详情">
              <button
                type="button"
                className={`status-pill ${
                  !device
                    ? 'status-pill-muted'
                    : device.found
                      ? 'status-pill-success'
                      : 'status-pill-danger'
                }`}
                onClick={() => setPage('dashboard')}
              >
                <UsbOutlined />
                <span className="mono-num">
                  {!device
                    ? 'B210 检测中'
                    : device.found
                      ? `B210 · ${device.serial || '在线'}`
                      : 'B210 未连接'}
                </span>
              </button>
            </Tooltip>

            <Tooltip title="台架体检：FPGA / UHD / NO_TX / /dev/shm / 活跃会话（本地 COM5/ADB 由脚本检查）">
              <button
                type="button"
                className={`status-pill ${
                  benchLoading
                    ? 'status-pill-muted'
                    : bench
                      ? bench.ok
                        ? 'status-pill-success'
                        : 'status-pill-danger'
                      : 'status-pill-muted'
                }`}
                onClick={() => void runBenchPreflight()}
              >
                <span
                  className={`status-dot ${
                    benchLoading ? 'muted' : bench ? (bench.ok ? 'success' : 'danger') : 'muted'
                  }`}
                />
                <span>
                  {benchLoading
                    ? '体检中…'
                    : bench
                      ? bench.ok
                        ? '台架 OK'
                        : '台架异常'
                      : '台架体检'}
                </span>
              </button>
            </Tooltip>

            <Tooltip title="查看磁盘与存储清理">
              <button
                type="button"
                className={`status-pill ${
                  typeof diskFreeGb !== 'number'
                    ? 'status-pill-muted'
                    : diskFreeGb < 20
                      ? 'status-pill-warning'
                      : 'status-pill-neutral'
                }`}
                onClick={() => setPage('storage')}
              >
                <HddOutlined />
                <span className="mono-num">
                  {typeof diskFreeGb === 'number' ? `${diskFreeGb.toFixed(1)} GB` : '-- GB'}
                </span>
              </button>
            </Tooltip>

            <Tooltip title={themeMode === 'dark' ? '切换到浅色报告主题' : '切换到暗色实验室主题'}>
              <button
                type="button"
                className="theme-toggle-btn"
                onClick={toggleThemeMode}
                aria-label="切换主题"
              >
                {themeMode === 'dark' ? <SunOutlined /> : <MoonOutlined />}
                <span className="theme-toggle-label">{themeMode === 'dark' ? '暗色' : '浅色'}</span>
              </button>
            </Tooltip>

            <Tooltip title="急停：立即终止当前射频发射/基带生成（Ctrl+Shift+X）">
              <button
                type="button"
                className="estop-btn"
                disabled={!isTxActive || stoppingTx}
                onClick={() => void handleStopTx()}
              >
                <PoweroffOutlined />
                <span>急停</span>
                <kbd>Ctrl+Shift+X</kbd>
              </button>
            </Tooltip>
          </div>
        </Header>

        <Content className="app-content">
          {page === 'console' ? (
            <Console />
          ) : (
            <Suspense
              fallback={
                <div style={{ padding: 48, textAlign: 'center' }}>
                  <Spin size="large" />
                </div>
              }
            >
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
              ) : page === 'storage' ? (
                <Storage />
              ) : page === 'settings' ? (
                <Settings />
              ) : null}
            </Suspense>
          )}
        </Content>
      </Layout>

      <Modal
        open={benchOpen}
        onCancel={() => setBenchOpen(false)}
        footer={null}
        title="台架体检"
        width={640}
      >
        {bench ? (
          <div className="bench-checks">
            {bench.checks.map((check) => (
              <div key={check.id} className="bench-check-row">
                <Tag
                  color={
                    check.ok === null ? 'default' : check.ok ? 'green' : 'red'
                  }
                  style={{ minWidth: 52, textAlign: 'center' }}
                >
                  {check.ok === null ? 'LOCAL' : check.ok ? 'OK' : 'FAIL'}
                </Tag>
                <b className="mono-num">{check.id}</b>
                <span style={{ flex: 1 }}>{check.detail}</span>
                {check.advice && check.ok === false ? (
                  <div className="bench-advice">→ {check.advice}</div>
                ) : null}
              </div>
            ))}
          </div>
        ) : null}
      </Modal>
    </Layout>
  )
}
