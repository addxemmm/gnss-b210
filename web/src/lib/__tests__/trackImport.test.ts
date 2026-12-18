// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import type { DualRxResponse } from '../api'
import { buildDualRxCompareRows } from '../dualRxCompare'
import { haversine } from '../geo'
import { applyImpairmentPreset, firstImpairmentError, IMPAIRMENT_PRESETS, type ImpairmentState } from '../impairments'
import {
  DUAL_RX_KML_TRACKS,
  buildDualRxKml,
  detectTrackFormat,
  parseTrackText,
} from '../trackImport'

const GPX_SAMPLE = `<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <trk><trkseg>
    <trkpt lat="31.2304" lon="121.4737"><ele>10.5</ele></trkpt>
    <trkpt lat="31.2314" lon="121.4747"><ele>12.5</ele></trkpt>
    <trkpt lat="31.2324" lon="121.4757"></trkpt>
  </trkseg></trk>
</gpx>`

const GPX_ROUTEPTS = `<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1">
  <rte>
    <rtept lat="39.9" lon="116.4"><ele>50</ele></rtept>
    <rtept lat="39.901" lon="116.401"/>
  </rte>
</gpx>`

const KML_SAMPLE = `<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <Placemark>
      <LineString>
        <coordinates>
          121.4737,31.2304,10
          121.4747,31.2314,12.5
        </coordinates>
      </LineString>
    </Placemark>
  </Document>
</kml>`

const KML_GX_SAMPLE = `<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2">
  <Document>
    <Placemark>
      <gx:Track>
        <when>2026-12-18T00:00:00Z</when>
        <gx:coord>121.4737 31.2304 10</gx:coord>
        <when>2026-12-18T00:00:01Z</when>
        <gx:coord>121.4747 31.2314 12.5</gx:coord>
      </gx:Track>
    </Placemark>
  </Document>
</kml>`

const NMEA_SAMPLE = [
  '$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47',
  '$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A',
  '$GNGGA,123520,4807.100,N,01131.100,E,1,09,0.8,546.2,M,46.9,M,,*5A',
  '$GNRMC,123520,A,4807.100,N,01131.100,E,022.4,084.4,230394,003.1,W*6A',
].join('\r\n')

describe('track format detection', () => {
  it('detects GPX, KML and NMEA from their headers', () => {
    expect(detectTrackFormat(GPX_SAMPLE)).toBe('gpx')
    expect(detectTrackFormat(KML_SAMPLE)).toBe('kml')
    expect(detectTrackFormat(KML_GX_SAMPLE)).toBe('kml')
    expect(detectTrackFormat(NMEA_SAMPLE)).toBe('nmea')
  })

  it('rejects empty and unrecognised content in Chinese', () => {
    expect(() => detectTrackFormat('  \n ')).toThrow(/轨迹文件为空/)
    expect(() => detectTrackFormat('hello world')).toThrow(/无法识别的轨迹格式/)
  })
})

describe('GPX import', () => {
  it('parses trkpt/ele into WGS84 points, start, GeoJSON coordinates and distance', () => {
    const track = parseTrackText(GPX_SAMPLE)
    expect(track.format).toBe('gpx')
    expect(track.points).toEqual([
      { lat: 31.2304, lon: 121.4737, alt: 10.5 },
      { lat: 31.2314, lon: 121.4747, alt: 12.5 },
      { lat: 31.2324, lon: 121.4757, alt: 0 },
    ])
    expect(track.start).toEqual({ lat: 31.2304, lon: 121.4737, alt: 10.5 })
    expect(track.coordinates[0]).toEqual([121.4737, 31.2304])
    expect(track.coordinates[2]).toEqual([121.4757, 31.2324])
    const expected =
      haversine(track.points[0], track.points[1]) +
      haversine(track.points[1], track.points[2])
    expect(track.distanceM).toBeCloseTo(expected, 6)
    expect(track.distanceM).toBeGreaterThan(250)
  })

  it('falls back to rtept when trkpt is absent', () => {
    const track = parseTrackText(GPX_ROUTEPTS)
    expect(track.points).toHaveLength(2)
    expect(track.points[0]).toEqual({ lat: 39.9, lon: 116.4, alt: 50 })
    expect(track.points[1].alt).toBe(0)
  })

  it('rejects GPX with fewer than two valid points', () => {
    const single = `<gpx xmlns="http://www.topografix.com/GPX/1/1"><trk><trkseg><trkpt lat="1" lon="2"/></trkseg></trk></gpx>`
    expect(() => parseTrackText(single)).toThrow(/GPX 轨迹点不足.*当前 1 个/)
  })
})

describe('KML import', () => {
  it('parses LineString coordinates tuples (lon,lat,alt)', () => {
    const track = parseTrackText(KML_SAMPLE)
    expect(track.format).toBe('kml')
    expect(track.points).toEqual([
      { lat: 31.2304, lon: 121.4737, alt: 10 },
      { lat: 31.2314, lon: 121.4747, alt: 12.5 },
    ])
    expect(track.start).toEqual({ lat: 31.2304, lon: 121.4737, alt: 10 })
    expect(track.coordinates).toEqual([
      [121.4737, 31.2304],
      [121.4747, 31.2314],
    ])
    expect(track.distanceM).toBeGreaterThan(100)
  })

  it('parses gx:Track gx:coord ("lon lat alt") tracks', () => {
    const track = parseTrackText(KML_GX_SAMPLE)
    expect(track.format).toBe('kml')
    expect(track.points).toHaveLength(2)
    expect(track.points[1]).toEqual({ lat: 31.2314, lon: 121.4747, alt: 12.5 })
  })

  it('rejects KML with fewer than two coordinates', () => {
    const bad = `<kml xmlns="http://www.opengis.net/kml/2.2"><Document><Placemark><LineString><coordinates>1,2</coordinates></LineString></Placemark></Document></kml>`
    expect(() => parseTrackText(bad)).toThrow(/KML 轨迹点不足.*当前 1 个/)
  })

  it('rejects malformed XML', () => {
    expect(() => parseTrackText('<kml><Document><Placemark></Document></kml>')).toThrow(
      /XML 解析失败/,
    )
  })
})

describe('NMEA import', () => {
  it('parses GGA/RMC DDMM.MMMM coordinates and dedupes identical epochs', () => {
    const track = parseTrackText(NMEA_SAMPLE)
    expect(track.format).toBe('nmea')
    // GGA + RMC for the same epoch collapse into one track point.
    expect(track.points).toHaveLength(2)
    expect(track.points[0].lat).toBeCloseTo(48 + 7.038 / 60, 7)
    expect(track.points[0].lon).toBeCloseTo(11 + 31.0 / 60, 7)
    expect(track.points[0].alt).toBeCloseTo(545.4, 6)
    expect(track.points[1].lat).toBeCloseTo(48 + 7.1 / 60, 7)
    expect(track.points[1].lon).toBeCloseTo(11 + 31.1 / 60, 7)
    expect(track.points[1].alt).toBeCloseTo(546.2, 6)
    expect(track.coordinates[0]).toEqual([track.points[0].lon, track.points[0].lat])
    expect(track.distanceM).toBeGreaterThan(150)
  })

  it('handles southern/western hemispheres and skips invalid fixes', () => {
    const text = [
      '$GPGGA,000001,3352.000,S,15112.000,W,1,08,0.9,20.0,M,0,M,,*00',
      '$GPRMC,000002,V,0000.000,N,00000.000,E,0,0,010101,,*00',
      '$GNGGA,000003,3352.100,S,15112.100,W,2,09,0.8,21.0,M,0,M,,*00',
    ].join('\n')
    const track = parseTrackText(text)
    expect(track.points).toHaveLength(2)
    expect(track.points[0].lat).toBeCloseTo(-(33 + 52 / 60), 7)
    expect(track.points[0].lon).toBeCloseTo(-(151 + 12 / 60), 7)
    expect(track.points[1].alt).toBeCloseTo(21, 6)
  })

  it('rejects NMEA with fewer than two valid fixes', () => {
    const single = '$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47'
    expect(() => parseTrackText(single)).toThrow(/NMEA 轨迹点不足.*当前 1 个/)
  })
})

function dualRxFixture(): DualRxResponse {
  return {
    available: true,
    generated_utc: '2026-12-18T10:00:00Z',
    run_id: 'run-42',
    summary: {
      ub482: {
        fix_type: 3,
        used_svs: 21,
        visible_svs: 23,
        cn0_max_dbhz: 45.5,
        p50_horizontal_m: 1.42,
        p95_horizontal_m: 1.85,
        max_horizontal_m: 2.34,
      },
      phone: {
        fix_acquired: true,
        used_svs: 13,
        visible_svs: 16,
        cn0_max_dbhz: 42.9,
        p50_horizontal_m: 2.47,
        p95_horizontal_m: 8.47,
        max_horizontal_m: 8.57,
        agc_median_db: -15.99,
      },
      underflows: 0,
      source_stalls: 2,
    },
    tracks: {
      truth: [
        { lat: 31.2304, lon: 121.4737, alt: 10 },
        { lat: 31.2314, lon: 121.4747, alt: 10 },
      ],
      ub482: [
        { lat: 31.2304, lon: 121.4737 },
        { lat: 31.2314, lon: 121.4747 },
      ],
      phone: [
        { lat: 31.2305, lon: 121.4738 },
        { lat: 31.2315, lon: 121.4748 },
      ],
    },
  }
}

describe('buildDualRxKml', () => {
  it('emits valid KML 2.2 with emerald/blue/amber styled LineStrings', () => {
    const doc = dualRxFixture()
    const kml = buildDualRxKml(doc)
    expect(kml.startsWith('<?xml version="1.0" encoding="UTF-8"?>')).toBe(true)
    expect(kml).toContain('<kml xmlns="http://www.opengis.net/kml/2.2">')
    expect(kml).toContain('<name>dual_rx_tracks · run-42</name>')

    expect(DUAL_RX_KML_TRACKS.map((s) => [s.key, s.color, s.hex])).toEqual([
      ['truth', 'ff5ec522', '#22c55e'],
      ['ub482', 'fff6823b', '#3b82f6'],
      ['phone', 'ff0b9ef5', '#f59e0b'],
    ])
    for (const style of DUAL_RX_KML_TRACKS) {
      expect(kml).toContain(`<Style id="${style.id}">`)
      expect(kml).toContain(`<color>${style.color}</color>`)
      expect(kml).toContain(`<styleUrl>#${style.id}</styleUrl>`)
    }
    expect(kml.match(/<Placemark /g)).toHaveLength(3)
    expect(kml).toContain('121.4737000,31.2304000,10.00 121.4747000,31.2314000,10.00')
    expect(kml).toContain('121.4738000,31.2305000,0.00')

    const parsed = new DOMParser().parseFromString(kml, 'application/xml')
    expect(parsed.getElementsByTagName('parsererror')).toHaveLength(0)
    expect(parsed.getElementsByTagName('Placemark')).toHaveLength(3)
    expect(parsed.getElementsByTagName('LineString')).toHaveLength(3)
  })

  it('skips tracks with fewer than two points and throws when none remain', () => {
    const doc = dualRxFixture()
    doc.tracks = {
      truth: [{ lat: 1, lon: 2 }],
      ub482: [
        { lat: 1, lon: 2 },
        { lat: 1.001, lon: 2.001 },
      ],
      phone: [],
    }
    const kml = buildDualRxKml(doc)
    expect(kml.match(/<Placemark /g)).toHaveLength(1)
    expect(kml).toContain('<Placemark id="placemark-ub482">')

    expect(() => buildDualRxKml({ ...doc, tracks: { truth: [], ub482: [], phone: [] } })).toThrow(
      /双机轨迹为空或有效点不足/,
    )
    expect(() => buildDualRxKml({ ...doc, tracks: null })).toThrow(/无法生成 KML/)
  })
})

describe('impairment quick presets', () => {
  const off: ImpairmentState = {
    elevCn0Model: 'off',
    maskSectors: [],
    multipath: '',
    jammers: [],
  }

  it('ships the four one-click chips with the expected patches', () => {
    expect(IMPAIRMENT_PRESETS.map((p) => p.label)).toEqual([
      '城市峡谷',
      '双阶干扰',
      '2-Ray 多径',
      '清空全部',
    ])
    const canyon = applyImpairmentPreset(off, 'urban_canyon')
    expect(canyon.elevCn0Model).toBe('hemisphere')
    expect(canyon.maskSectors).toEqual(['330:30:40', '150:210:40'])
    const jam = applyImpairmentPreset(off, 'dual_jammer')
    expect(jam.jammers).toEqual(['band:0:12:85:110', 'band:0:22:135:160'])
    const ray = applyImpairmentPreset(off, 'two_ray')
    expect(ray.multipath).toBe('0.5:6:0.2')
  })

  it('merges chip fields and clears everything with 清空全部', () => {
    let state = applyImpairmentPreset(off, 'urban_canyon')
    state = applyImpairmentPreset(state, 'dual_jammer')
    state = applyImpairmentPreset(state, 'two_ray')
    expect(state).toEqual({
      elevCn0Model: 'hemisphere',
      maskSectors: ['330:30:40', '150:210:40'],
      multipath: '0.5:6:0.2',
      jammers: ['band:0:12:85:110', 'band:0:22:135:160'],
    })
    expect(firstImpairmentError(state)).toBeNull()
    expect(applyImpairmentPreset(state, 'clear')).toEqual(off)
  })

  it('returns fresh arrays so panel state is never mutated in place', () => {
    const next = applyImpairmentPreset(off, 'urban_canyon')
    next.maskSectors.push('0:10:5')
    expect(off.maskSectors).toEqual([])
    expect(applyImpairmentPreset(off, 'urban_canyon').maskSectors).toEqual([
      '330:30:40',
      '150:210:40',
    ])
  })
})

describe('dual-RX comparison rows', () => {
  it('extracts UB482 and Mi 10 columns from the summary', () => {
    const rows = buildDualRxCompareRows(dualRxFixture())
    expect(rows).toEqual([
      {
        key: 'ub482',
        receiver: 'Unicore UB482',
        fix: 'type 3',
        usedVisible: '21 / 23',
        cn0: '45.5',
        p50P95: '1.42 / 1.85',
        maxError: '2.34',
        agc: '—',
        tx: '0 / 2',
      },
      {
        key: 'phone',
        receiver: 'Xiaomi Mi 10',
        fix: '已定位',
        usedVisible: '13 / 16',
        cn0: '42.9',
        p50P95: '2.47 / 8.47',
        maxError: '8.57',
        agc: '-15.99',
        tx: '0 / 2',
      },
    ])
  })

  it('tolerates missing receiver summaries and legacy aliases', () => {
    const rows = buildDualRxCompareRows({
      available: true,
      generated_utc: null,
      run_id: null,
      summary: {
        ub482: { dynamic: { p50_horizontal_m: 1, p95_m: 2, max_m: 3 }, used: 5, visible: 8 },
        phone: null,
      },
      tracks: null,
    })
    expect(rows[0]).toMatchObject({
      fix: '—',
      usedVisible: '5 / 8',
      cn0: '—',
      p50P95: '1.00 / 2.00',
      maxError: '3.00',
      tx: '— / —',
    })
    expect(rows[1]).toMatchObject({
      fix: '—',
      usedVisible: '— / —',
      p50P95: '— / —',
    })
  })
})
