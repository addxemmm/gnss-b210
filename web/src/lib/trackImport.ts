import type { DualRxPoint, DualRxResponse } from './api'
import { haversine } from './geo'

export type TrackFormat = 'gpx' | 'kml' | 'nmea'

export type TrackPoint = { lat: number; lon: number; alt: number }

export type ParsedTrack = {
  format: TrackFormat
  points: TrackPoint[]
  distanceM: number
  start: TrackPoint
  coordinates: [number, number][]
}

export type DualRxKmlTrackKey = 'truth' | 'ub482' | 'phone'

export type DualRxKmlStyle = {
  key: DualRxKmlTrackKey
  /** KML Style id + LineString styleUrl fragment. */
  id: string
  name: string
  /** KML aabbggrr colour. */
  color: string
  /** CSS hex for documentation and UI parity. */
  hex: string
}

/**
 * KML 2.2 styles for the dual-RX overlay.  KML colours are aabbggrr:
 * truth #22c55e (emerald), UB482 #3b82f6 (blue), Mi 10 #f59e0b (amber).
 */
export const DUAL_RX_KML_TRACKS: ReadonlyArray<DualRxKmlStyle> = [
  { key: 'truth', id: 'track-truth', name: 'Truth', color: 'ff5ec522', hex: '#22c55e' },
  { key: 'ub482', id: 'track-ub482', name: 'Unicore UB482', color: 'fff6823b', hex: '#3b82f6' },
  { key: 'phone', id: 'track-phone', name: 'Xiaomi Mi 10', color: 'ff0b9ef5', hex: '#f59e0b' },
]

function isValidLatLon(lat: number, lon: number): boolean {
  return (
    Number.isFinite(lat) &&
    Number.isFinite(lon) &&
    lat >= -90 &&
    lat <= 90 &&
    lon >= -180 &&
    lon <= 180
  )
}

function attrNumber(el: Element, name: string): number | null {
  const raw = el.getAttribute(name)
  if (raw == null || !raw.trim()) return null
  const value = Number(raw)
  return Number.isFinite(value) ? value : null
}

function textNumber(el: Element | null): number | null {
  const raw = el?.textContent?.trim()
  if (!raw) return null
  const value = Number(raw)
  return Number.isFinite(value) ? value : null
}

function allElements(root: Document | Element): Element[] {
  return Array.from(root.getElementsByTagName('*'))
}

function elementsNamed(root: Document | Element, local: string): Element[] {
  return allElements(root).filter((el) => (el.localName || el.tagName) === local)
}

function firstChildNamed(el: Element, local: string): Element | null {
  for (const child of Array.from(el.children)) {
    if ((child.localName || child.tagName) === local) return child
  }
  return null
}

function parseXml(text: string): Document {
  if (typeof DOMParser === 'undefined') {
    throw new Error('当前环境不支持 XML 解析（需要 DOMParser），请在浏览器中导入 GPX/KML')
  }
  const doc = new DOMParser().parseFromString(text, 'application/xml')
  const err = allElements(doc).find(
    (el) => (el.localName || el.tagName).toLowerCase() === 'parsererror',
  )
  if (err) {
    const detail = (err.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 120)
    throw new Error(`XML 解析失败：${detail || '文件格式错误'}`)
  }
  return doc
}

function parseGpx(text: string): TrackPoint[] {
  const doc = parseXml(text)
  let nodes = elementsNamed(doc, 'trkpt')
  if (!nodes.length) nodes = elementsNamed(doc, 'rtept')
  const points: TrackPoint[] = []
  for (const node of nodes) {
    const lat = attrNumber(node, 'lat')
    const lon = attrNumber(node, 'lon')
    if (lat == null || lon == null || !isValidLatLon(lat, lon)) continue
    const alt = textNumber(firstChildNamed(node, 'ele')) ?? 0
    points.push({ lat, lon, alt })
  }
  if (points.length < 2) {
    throw new Error(
      `GPX 轨迹点不足（至少需要 2 个有效 trkpt/rtept 点，当前 ${points.length} 个）`,
    )
  }
  return points
}

function parseKmlTuple(raw: string, separator: ',' | ' '): TrackPoint | null {
  const parts = raw
    .split(separator)
    .map((part) => part.trim())
    .filter((part) => part.length > 0)
  if (parts.length < 2) return null
  const lon = Number(parts[0])
  const lat = Number(parts[1])
  const alt = parts.length > 2 && parts[2] !== '' ? Number(parts[2]) : 0
  if (!isValidLatLon(lat, lon) || !Number.isFinite(alt)) return null
  return { lat, lon, alt }
}

function parseKml(text: string): TrackPoint[] {
  const doc = parseXml(text)
  const points: TrackPoint[] = []
  for (const line of elementsNamed(doc, 'LineString')) {
    for (const el of elementsNamed(line, 'coordinates')) {
      const tuples = (el.textContent ?? '').trim().split(/\s+/)
      for (const tuple of tuples) {
        if (!tuple) continue
        const point = parseKmlTuple(tuple, ',')
        if (point) points.push(point)
      }
    }
  }
  if (points.length < 2) {
    // gx:Track extension carries one coordinate per <gx:coord> ("lon lat alt").
    for (const el of elementsNamed(doc, 'coord')) {
      const raw = (el.textContent ?? '').trim()
      if (!raw) continue
      const point = parseKmlTuple(raw.replace(/\s+/g, ' '), ' ')
      if (point) points.push(point)
    }
  }
  if (points.length < 2) {
    throw new Error(
      `KML 轨迹点不足（至少需要 2 个有效 LineString/gx:coord 坐标点，当前 ${points.length} 个）`,
    )
  }
  return points
}

function nmeaDegrees(raw: string | undefined, hemi: string | undefined, axis: 'lat' | 'lon'): number | null {
  const value = (raw ?? '').trim()
  const h = (hemi ?? '').trim().toUpperCase()
  if (!value || !h) return null
  const num = Number(value)
  if (!Number.isFinite(num) || num < 0) return null
  const deg = Math.floor(num / 100)
  const minutes = num - deg * 100
  if (minutes >= 60) return null
  let out = deg + minutes / 60
  if (axis === 'lat') {
    if (h === 'S') out = -out
    else if (h !== 'N') return null
  } else if (h === 'W') out = -out
  else if (h !== 'E') return null
  return out
}

function parseNmea(text: string): TrackPoint[] {
  const points: TrackPoint[] = []
  let lastAlt = 0
  const pushPoint = (point: TrackPoint) => {
    const last = points[points.length - 1]
    if (last && last.lat === point.lat && last.lon === point.lon) {
      if (last.alt === 0 && point.alt !== 0) last.alt = point.alt
      return
    }
    points.push(point)
  }
  for (const sentence of text.split('$')) {
    const body = sentence.split('*')[0].trim()
    if (!body) continue
    const fields = body.split(',')
    const tag = (fields[0] ?? '').trim().toUpperCase()
    if (!/^G[A-Z0-9]{1,2}(?:GGA|RMC)$/.test(tag)) continue
    if (tag.endsWith('GGA')) {
      const qualityRaw = (fields[6] ?? '').trim()
      if (qualityRaw && Number(qualityRaw) <= 0) continue
      const lat = nmeaDegrees(fields[2], fields[3], 'lat')
      const lon = nmeaDegrees(fields[4], fields[5], 'lon')
      if (lat == null || lon == null || !isValidLatLon(lat, lon)) continue
      const altRaw = (fields[9] ?? '').trim()
      const altNum = altRaw ? Number(altRaw) : NaN
      const alt = Number.isFinite(altNum) ? altNum : lastAlt
      lastAlt = alt
      pushPoint({ lat, lon, alt })
    } else {
      const status = (fields[2] ?? '').trim().toUpperCase()
      if (status !== 'A' && status !== '') continue
      const lat = nmeaDegrees(fields[3], fields[4], 'lat')
      const lon = nmeaDegrees(fields[5], fields[6], 'lon')
      if (lat == null || lon == null || !isValidLatLon(lat, lon)) continue
      pushPoint({ lat, lon, alt: lastAlt })
    }
  }
  if (points.length < 2) {
    throw new Error(
      `NMEA 轨迹点不足（至少需要 2 个有效 $G*GGA/$G*RMC 定位点，当前 ${points.length} 个）`,
    )
  }
  return points
}

/** Detect a GPX 1.1, KML 2.2 or NMEA ($G*GGA / $G*RMC) track from its text. */
export function detectTrackFormat(text: string): TrackFormat {
  const raw = text.replace(/^\uFEFF/, '').trim()
  if (!raw) throw new Error('轨迹文件为空，无法识别格式（支持 GPX / KML / NMEA）')
  if (/<gpx[\s>]/i.test(raw) || /topografix\.com\/GPX/i.test(raw)) return 'gpx'
  if (
    /<kml[\s>]/i.test(raw) ||
    /<LineString[\s>]/i.test(raw) ||
    /<Placemark[\s>]/i.test(raw) ||
    /<gx:Track[\s>]/i.test(raw)
  ) {
    return 'kml'
  }
  if (/\$G[A-Z0-9]{1,2}(?:GGA|RMC),/i.test(raw)) return 'nmea'
  throw new Error('无法识别的轨迹格式：仅支持 GPX 1.1、KML 2.2 或 NMEA（$G*GGA / $G*RMC）')
}

/** Parse GPX/KML/NMEA text into a WGS84 track ready for Console route import. */
export function parseTrackText(text: string): ParsedTrack {
  const raw = text.replace(/^\uFEFF/, '')
  const format = detectTrackFormat(raw)
  const points =
    format === 'gpx' ? parseGpx(raw) : format === 'kml' ? parseKml(raw) : parseNmea(raw)
  const coordinates: [number, number][] = points.map((p) => [p.lon, p.lat])
  let distanceM = 0
  for (let i = 1; i < points.length; i += 1) {
    distanceM += haversine(points[i - 1], points[i])
  }
  const first = points[0]
  return {
    format,
    points,
    distanceM,
    start: { lat: first.lat, lon: first.lon, alt: first.alt },
    coordinates,
  }
}

function escapeXml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;')
}

function formatKmlCoordinate(point: DualRxPoint): string {
  const alt = typeof point.alt === 'number' && Number.isFinite(point.alt) ? point.alt : 0
  return `${point.lon.toFixed(7)},${point.lat.toFixed(7)},${alt.toFixed(2)}`
}

/**
 * Build a self-contained KML 2.2 document with the Truth / UB482 / Mi 10
 * LineStrings coloured for Google Earth.  Works fully offline.
 */
export function buildDualRxKml(dualRx: DualRxResponse): string {
  const tracks = dualRx.tracks
  const placemarks: string[] = []
  for (const style of DUAL_RX_KML_TRACKS) {
    const raw = tracks?.[style.key] ?? []
    const points = raw.filter(
      (p) => isValidLatLon(p.lat, p.lon) && (p.alt == null || Number.isFinite(p.alt)),
    )
    if (points.length < 2) continue
    placemarks.push(
      [
        `    <Placemark id="placemark-${style.key}">`,
        `      <name>${escapeXml(style.name)}</name>`,
        `      <styleUrl>#${style.id}</styleUrl>`,
        '      <LineString>',
        '        <tessellate>1</tessellate>',
        '        <altitudeMode>clampToGround</altitudeMode>',
        `        <coordinates>${points.map(formatKmlCoordinate).join(' ')}</coordinates>`,
        '      </LineString>',
        '    </Placemark>',
      ].join('\n'),
    )
  }
  if (!placemarks.length) {
    throw new Error('双机轨迹为空或有效点不足（至少需要 2 点），无法生成 KML')
  }
  const docName = dualRx.run_id ? `dual_rx_tracks · ${dualRx.run_id}` : 'dual_rx_tracks'
  const lines: string[] = [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<kml xmlns="http://www.opengis.net/kml/2.2">',
    '  <Document>',
    `    <name>${escapeXml(docName)}</name>`,
    '    <description>GNSS B210 dual-RX comparison: Truth (emerald), Unicore UB482 (blue), Xiaomi Mi 10 (amber)</description>',
  ]
  for (const style of DUAL_RX_KML_TRACKS) {
    lines.push(
      `    <Style id="${style.id}">`,
      '      <LineStyle>',
      `        <color>${style.color}</color>`,
      '        <width>3</width>',
      '      </LineStyle>',
      '    </Style>',
    )
  }
  lines.push(...placemarks)
  lines.push('  </Document>', '</kml>')
  return `${lines.join('\n')}\n`
}
