import { create } from 'zustand'
import { getQuickStatus, type QuickStatus, type RouteItem } from '../lib/api'

export type PageKey =
  | 'console'
  | 'dashboard'
  | 'scene'
  | 'motion'
  | 'gnss'
  | 'ephemeris'
  | 'jobs'
  | 'storage'
  | 'settings'

export type StaticPoint = {
  lat: number
  lon: number
  alt: number
}

export type ThemeMode = 'dark' | 'light'

const THEME_STORAGE_KEY = 'gnss_theme_mode'

/** Lab default is dark; a stored preference always wins. */
function readThemeMode(): ThemeMode {
  try {
    const stored = localStorage.getItem(THEME_STORAGE_KEY)
    return stored === 'light' ? 'light' : 'dark'
  } catch {
    return 'dark'
  }
}

function applyThemeMode(mode: ThemeMode) {
  try {
    document.documentElement.dataset.theme = mode
  } catch {
    // SSR / test environment without a document.
  }
}

type AppState = {
  page: PageKey
  setPage: (page: PageKey) => void
  themeMode: ThemeMode
  toggleThemeMode: () => void
  siderCollapsed: boolean
  setSiderCollapsed: (collapsed: boolean) => void
  staticPoint: StaticPoint | null
  setStaticPoint: (point: StaticPoint) => void
  clearStaticPoint: () => void
  pendingRoute: RouteItem | null
  setPendingRoute: (route: RouteItem | null) => void
  quickStatus: QuickStatus | null
  setQuickStatus: (status: QuickStatus | null) => void
  refreshQuickStatus: () => Promise<void>
}

const initialThemeMode = readThemeMode()
applyThemeMode(initialThemeMode)

export const useAppStore = create<AppState>((set) => ({
  page: 'console',
  setPage: (page) => set({ page }),
  themeMode: initialThemeMode,
  toggleThemeMode: () =>
    set((state) => {
      const themeMode: ThemeMode = state.themeMode === 'dark' ? 'light' : 'dark'
      try {
        localStorage.setItem(THEME_STORAGE_KEY, themeMode)
      } catch {
        // Storage can be unavailable (private mode / Vitest); in-memory wins.
      }
      applyThemeMode(themeMode)
      return { themeMode }
    }),
  siderCollapsed: false,
  setSiderCollapsed: (collapsed) => set({ siderCollapsed: collapsed }),
  staticPoint: null,
  setStaticPoint: (point) => set({ staticPoint: point }),
  clearStaticPoint: () => set({ staticPoint: null }),
  pendingRoute: null,
  setPendingRoute: (route) => set({ pendingRoute: route }),
  quickStatus: null,
  setQuickStatus: (status) => set({ quickStatus: status }),
  refreshQuickStatus: async () => {
    try {
      const status = await getQuickStatus()
      set({ quickStatus: status })
    } catch {
      // Preserve last known quickStatus on transient network errors.
    }
  },
}))
