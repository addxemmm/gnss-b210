import { theme, type ThemeConfig } from 'antd'
import type { ThemeMode } from './store/appStore'

export const THEME_COLORS = {
  colorPrimary: '#2563eb',
  colorInfo: '#0284c7',
  colorSuccess: '#16a34a',
  colorWarning: '#d97706',
  colorError: '#dc2626',
  colorBgLayout: '#f1f5f9',
  colorBgContainer: '#ffffff',
  colorBorderSecondary: '#e2e8f0',
  siderBg: '#0f172a',
  siderBorder: '#1e293b',
  siderText: '#cbd5e1',
  siderMuted: '#64748b',
  textPrimary: '#0f172a',
  textSecondary: '#475569',
  textMuted: '#64748b',
  terminalBg: '#0b1220',
  terminalText: '#e2e8f0',
} as const

/** Dark lab palette: instrument rack, not a marketing page. */
export const DARK_THEME_COLORS = {
  colorPrimary: '#38bdf8',
  colorInfo: '#22d3ee',
  colorSuccess: '#10b981',
  colorWarning: '#f59e0b',
  colorError: '#ef4444',
  colorBgLayout: '#0b1120',
  colorBgContainer: '#111827',
  colorBgElevated: '#1e293b',
  colorBorderSecondary: '#1e293b',
  colorBorder: '#334155',
  textPrimary: '#e2e8f0',
  textSecondary: '#cbd5e1',
  textMuted: '#94a3b8',
} as const

const sharedComponents = {
  Card: {
    borderRadiusLG: 12,
    paddingLG: 16,
    headerFontSize: 14,
    headerHeight: 44,
  },
  Button: {
    borderRadius: 8,
    controlHeight: 34,
    fontWeight: 500,
  },
  Tag: {
    borderRadiusSM: 6,
  },
} satisfies ThemeConfig['components']

export const appTheme: ThemeConfig = {
  token: {
    colorPrimary: THEME_COLORS.colorPrimary,
    colorInfo: THEME_COLORS.colorInfo,
    colorSuccess: THEME_COLORS.colorSuccess,
    colorWarning: THEME_COLORS.colorWarning,
    colorError: THEME_COLORS.colorError,
    colorBgLayout: THEME_COLORS.colorBgLayout,
    colorBgContainer: THEME_COLORS.colorBgContainer,
    colorBorderSecondary: THEME_COLORS.colorBorderSecondary,
    borderRadius: 10,
    fontFamily:
      "-apple-system, BlinkMacSystemFont, 'Segoe UI', 'PingFang SC', 'Microsoft YaHei', sans-serif",
  },
  components: {
    Layout: {
      siderBg: THEME_COLORS.siderBg,
      headerBg: THEME_COLORS.colorBgContainer,
      headerHeight: 56,
      headerPadding: '0 20px',
      bodyBg: THEME_COLORS.colorBgLayout,
    },
    Menu: {
      darkItemBg: THEME_COLORS.siderBg,
      darkSubMenuItemBg: THEME_COLORS.siderBg,
      darkItemColor: THEME_COLORS.siderText,
      darkItemHoverColor: '#ffffff',
      darkItemHoverBg: 'rgba(148, 163, 184, 0.14)',
      darkItemSelectedBg: THEME_COLORS.colorPrimary,
      darkItemSelectedColor: '#ffffff',
      darkGroupTitleColor: THEME_COLORS.siderMuted,
      itemBorderRadius: 8,
      itemMarginInline: 8,
      itemHeight: 38,
    },
    ...sharedComponents,
    Table: {
      headerBg: '#f8fafc',
      headerColor: '#334155',
      borderColor: THEME_COLORS.colorBorderSecondary,
      rowHoverBg: '#f8fafc',
      cellPaddingBlock: 10,
    },
  },
}

export function getAppTheme(mode: ThemeMode): ThemeConfig {
  if (mode === 'light') return appTheme
  const d = DARK_THEME_COLORS
  return {
    algorithm: theme.darkAlgorithm,
    token: {
      colorPrimary: d.colorPrimary,
      colorInfo: d.colorInfo,
      colorSuccess: d.colorSuccess,
      colorWarning: d.colorWarning,
      colorError: d.colorError,
      colorBgLayout: d.colorBgLayout,
      colorBgContainer: d.colorBgContainer,
      colorBgElevated: d.colorBgElevated,
      colorBorder: d.colorBorder,
      colorBorderSecondary: d.colorBorderSecondary,
      colorText: d.textPrimary,
      colorTextSecondary: d.textSecondary,
      colorTextTertiary: d.textMuted,
      borderRadius: 10,
      fontFamily:
        "-apple-system, BlinkMacSystemFont, 'Segoe UI', 'PingFang SC', 'Microsoft YaHei', sans-serif",
    },
    components: {
      Layout: {
        siderBg: '#0b1120',
        headerBg: '#0f172a',
        headerHeight: 56,
        headerPadding: '0 20px',
        bodyBg: d.colorBgLayout,
      },
      Menu: {
        darkItemBg: '#0b1120',
        darkSubMenuItemBg: '#0b1120',
        darkItemColor: '#94a3b8',
        darkItemHoverColor: '#e2e8f0',
        darkItemHoverBg: 'rgba(56, 189, 248, 0.10)',
        darkItemSelectedBg: 'rgba(56, 189, 248, 0.16)',
        darkItemSelectedColor: '#38bdf8',
        darkGroupTitleColor: '#64748b',
        itemBorderRadius: 8,
        itemMarginInline: 8,
        itemHeight: 38,
      },
      ...sharedComponents,
      Table: {
        headerBg: '#0f172a',
        headerColor: '#cbd5e1',
        borderColor: '#1e293b',
        rowHoverBg: '#16213b',
        cellPaddingBlock: 10,
      },
      Tabs: {
        itemColor: '#94a3b8',
        itemHoverColor: '#e2e8f0',
        itemSelectedColor: '#38bdf8',
        inkBarColor: '#38bdf8',
      },
      Segmented: {
        itemSelectedBg: 'rgba(56, 189, 248, 0.18)',
        itemSelectedColor: '#7dd3fc',
        trackBg: '#0f172a',
      },
      Card: {
        ...sharedComponents.Card,
        colorBgContainer: d.colorBgContainer,
      },
    },
  }
}
