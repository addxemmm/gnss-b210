import { describe, expect, it } from 'vitest'
import { describeSignalScope, isTxActive } from '../signalScope'

type SessionArg = Parameters<typeof describeSignalScope>[0]

function session(
  state: string,
  signal: string,
  mode: 'static' | 'route' = 'static',
): SessionArg {
  return { state, signal, mode } as unknown as SessionArg
}

describe('isTxActive', () => {
  it('only treats in-flight session states as active', () => {
    expect(isTxActive('transmitting')).toBe(true)
    expect(isTxActive('generating')).toBe(true)
    expect(isTxActive('stopped')).toBe(false)
    expect(isTxActive('done')).toBe(false)
    expect(isTxActive(undefined)).toBe(false)
  })
})

describe('describeSignalScope', () => {
  it('reports the on-air signal, not the stale picker default', () => {
    const scope = describeSignalScope(session('transmitting', 'BeiDou B1I'), 'GPS L1 C/A', 'static')
    expect(scope.active).toBe(true)
    expect(scope.liveSignal).toBe('BeiDou B1I')
    expect(scope.lastSignal).toBeNull()
    expect(scope.mismatch).toBe(true)
    expect(scope.label).toBe('发射中 · 静态定位 · BeiDou B1I')
  })

  it('keeps the route mode of the live session in the label', () => {
    const scope = describeSignalScope(session('transmitting', 'BeiDou B1I', 'route'), 'GPS L1 C/A', 'static')
    expect(scope.label).toBe('发射中 · 路径运动 · BeiDou B1I')
  })

  it('falls back to the pending selection after a session stops', () => {
    const scope = describeSignalScope(session('stopped', 'BeiDou B1I'), 'GPS L1 C/A', 'static')
    expect(scope.active).toBe(false)
    expect(scope.liveSignal).toBeNull()
    expect(scope.lastSignal).toBe('BeiDou B1I')
    expect(scope.mismatch).toBe(false)
    expect(scope.label).toBe('待发射 · 静态定位 · GPS L1 C/A')
  })

  it('describes the pending selection when there is no session', () => {
    const scope = describeSignalScope(null, 'Galileo E1', 'route')
    expect(scope.active).toBe(false)
    expect(scope.liveSignal).toBeNull()
    expect(scope.lastSignal).toBeNull()
    expect(scope.label).toBe('待发射 · 路径运动 · Galileo E1')
  })
})
