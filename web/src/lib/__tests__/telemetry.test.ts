import { describe, expect, it } from 'vitest'
import {
  classifyLogLine,
  mergeTelemetry,
  parseTxLogLine,
  shmTone,
  underflowTone,
} from '../telemetry'

describe('tx log telemetry parsing', () => {
  it('parses a progress line', () => {
    const line =
      'progress: 120.5 s / 1800.0 s | 1 / 2 samples (50.0%) | 10.000 Msps | underflows=4'
    expect(parseTxLogLine(line)).toEqual({ sentS: 120.5, rateMsps: 10, underflows: 4 })
  })

  it('parses the final summary line', () => {
    const line =
      'done | samples=1 (1800.0 s) | wall=1800.2 s | avg=20.460 Msps | ' +
      'underflows=0 | async_errors=0 | send_timeouts=0'
    expect(parseTxLogLine(line)).toEqual({ rateMsps: 20.46, underflows: 0 })
  })

  it('parses source stalls and online gain control lines', () => {
    expect(parseTxLogLine('stalls=0')).toEqual({ sourceStalls: 0 })
    expect(parseTxLogLine('source_stalls=3')).toEqual({ sourceStalls: 3 })
    expect(parseTxLogLine('[control] set_tx_gain=89.75')).toEqual({ gainOnline: 89.75 })
  })

  it('ignores unrelated lines', () => {
    expect(parseTxLogLine('tx0: rate=10.000 Msps freq=1602.000 MHz')).toBeNull()
    expect(parseTxLogLine('')).toBeNull()
  })

  it('merges partial telemetry without dropping known values', () => {
    expect(mergeTelemetry({ underflows: 0 }, { sentS: 12 })).toEqual({ underflows: 0, sentS: 12 })
    expect(mergeTelemetry({ underflows: 2 }, null)).toEqual({ underflows: 2 })
    expect(mergeTelemetry(null, { rateMsps: 5 })).toEqual({ rateMsps: 5 })
    expect(
      mergeTelemetry({ sourceStalls: 0, gainOnline: 85 }, { gainOnline: 89.75 }),
    ).toEqual({ sourceStalls: 0, gainOnline: 89.75 })
  })
})

describe('log line classification', () => {
  it('classifies underflow / error / warning / info lines', () => {
    expect(classifyLogLine('warning: 2 TX underflow(s)')).toBe('underflow')
    expect(classifyLogLine('error: device lost')).toBe('error')
    expect(classifyLogLine('warning: actual TX rate differs')).toBe('warn')
    expect(classifyLogLine('$ gnss-tx --follow-dir')).toBe('info')
    expect(classifyLogLine('[control] set_tx_gain=89.75')).toBe('info')
    expect(classifyLogLine('progress: 1 s / 10 s')).toBe('normal')
  })
})

describe('status tones', () => {
  it('warns below 13 GB of shm and on any underflow', () => {
    expect(shmTone(20)).toBe('ok')
    expect(shmTone(12.9)).toBe('warn')
    expect(shmTone(undefined)).toBe('none')
    expect(underflowTone(0)).toBe('ok')
    expect(underflowTone(1)).toBe('warn')
    expect(underflowTone(null)).toBe('none')
  })
})
