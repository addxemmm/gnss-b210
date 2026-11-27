import type { ThemeConfig } from 'antd'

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
    Card: {
      borderRadiusLG: 12,
      paddingLG: 16,
      headerFontSize: 14,
      headerHeight: 44,
    },
    Table: {
      headerBg: '#f8fafc',
      headerColor: '#334155',
      borderColor: THEME_COLORS.colorBorderSecondary,
      rowHoverBg: '#f8fafc',
      cellPaddingBlock: 10,
    },
    Button: {
      borderRadius: 8,
      controlHeight: 34,
      fontWeight: 500,
    },
    Tag: {
      borderRadiusSM: 6,
    },
  },
}
