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

type AppState = {
  page: PageKey
  setPage: (page: PageKey) => void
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

export const useAppStore = create<AppState>((set) => ({
  page: 'console',
  setPage: (page) => set({ page }),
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
