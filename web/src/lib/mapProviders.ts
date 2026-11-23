import type { Crs } from './coords'

export type MapProviderId =
  | 'osm'
  | 'osm-hot'
  | 'carto-light'
  | 'esri-imagery'
  | 'amap-vector'
  | 'amap-satellite'

export type MapProvider = {
  id: MapProviderId
  name: string
  url: string
  subdomains?: string[]
  attribution: string
  crs: Crs
  maxZoom: number
}

export const MAP_PROVIDERS: MapProvider[] = [
  {
    id: 'osm',
    name: 'OSM 标准（国外）',
    url: 'https://tile.openstreetmap.org/{z}/{x}/{y}.png',
    attribution: '&copy; OpenStreetMap contributors',
    crs: 'WGS84',
    maxZoom: 19,
  },
  {
    id: 'osm-hot',
    name: 'OSM HOT（国外）',
    url: 'https://a.tile.openstreetmap.fr/hot/{z}/{x}/{y}.png',
    attribution: '&copy; OpenStreetMap contributors, HOT',
    crs: 'WGS84',
    maxZoom: 19,
  },
  {
    id: 'carto-light',
    name: 'Carto Light（国外）',
    url: 'https://{s}.basemaps.cartocdn.com/light_all/{z}/{x}/{y}{r}.png',
    subdomains: ['a', 'b', 'c', 'd'],
    attribution: '&copy; OpenStreetMap contributors &copy; CARTO',
    crs: 'WGS84',
    maxZoom: 20,
  },
  {
    id: 'esri-imagery',
    name: 'Esri 卫星（国外）',
    url: 'https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}',
    attribution: 'Tiles &copy; Esri',
    crs: 'WGS84',
    maxZoom: 19,
  },
  {
    id: 'amap-vector',
    name: '高德矢量（国内，GCJ-02）',
    url: 'https://webrd0{s}.is.autonavi.com/appmaptile?lang=zh_cn&size=1&scale=1&style=8&x={x}&y={y}&z={z}',
    subdomains: ['1', '2', '3', '4'],
    attribution: '&copy; 高德地图',
    crs: 'GCJ02',
    maxZoom: 18,
  },
  {
    id: 'amap-satellite',
    name: '高德卫星（国内，GCJ-02）',
    url: 'https://webst0{s}.is.autonavi.com/appmaptile?style=6&x={x}&y={y}&z={z}',
    subdomains: ['1', '2', '3', '4'],
    attribution: '&copy; 高德地图',
    crs: 'GCJ02',
    maxZoom: 18,
  },
]

export const DEFAULT_PROVIDER = MAP_PROVIDERS.find((p) => p.id === 'amap-vector') ?? MAP_PROVIDERS[0]

export function providerById(id: MapProviderId): MapProvider {
  return MAP_PROVIDERS.find((p) => p.id === id) ?? DEFAULT_PROVIDER
}
