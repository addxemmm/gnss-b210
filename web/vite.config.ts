import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    proxy: {
      '/api': 'http://127.0.0.1:8080',
      '/ws': { target: 'ws://127.0.0.1:8080', ws: true },
    },
  },
  build: {
    outDir: 'dist',
    sourcemap: false,
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (!id.includes('node_modules')) return undefined
          const path = id.replace(/\\/g, '/')
          if (
            path.includes('/react-dom/') ||
            path.includes('/react/') ||
            path.includes('/scheduler/') ||
            path.includes('/zustand/') ||
            path.includes('/@tanstack/')
          ) {
            return 'vendor-react'
          }
          if (path.includes('/antd/') || path.includes('/@ant-design/') || path.includes('/rc-')) {
            return 'vendor-antd'
          }
          if (path.includes('/echarts/') || path.includes('/zrender/')) return 'vendor-echarts'
          if (
            path.includes('/leaflet/') ||
            path.includes('/react-leaflet/') ||
            path.includes('/@react-leaflet/')
          ) {
            return 'vendor-leaflet'
          }
          return undefined
        },
      },
    },
  },
})
