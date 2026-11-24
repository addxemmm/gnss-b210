import { create } from 'zustand'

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
  staticPoint: StaticPoint | null
  setStaticPoint: (point: StaticPoint) => void
  clearStaticPoint: () => void
}

export const useAppStore = create<AppState>((set) => ({
  page: 'console',
  setPage: (page) => set({ page }),
  staticPoint: null,
  setStaticPoint: (point) => set({ staticPoint: point }),
  clearStaticPoint: () => set({ staticPoint: null }),
}))
