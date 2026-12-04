import React, { useEffect } from 'react'
import ReactDOM from 'react-dom/client'
import { App as AntApp, ConfigProvider } from 'antd'
import zhCN from 'antd/locale/zh_CN'
import App from './App'
import { getAppTheme } from './theme'
import { useAppStore } from './store/appStore'
import './styles.css'

function ThemedRoot() {
  const themeMode = useAppStore((s) => s.themeMode)

  useEffect(() => {
    document.documentElement.dataset.theme = themeMode
    document.documentElement.style.colorScheme = themeMode
  }, [themeMode])

  return (
    <ConfigProvider locale={zhCN} theme={getAppTheme(themeMode)}>
      <AntApp>
        <App />
      </AntApp>
    </ConfigProvider>
  )
}

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <ThemedRoot />
  </React.StrictMode>,
)
