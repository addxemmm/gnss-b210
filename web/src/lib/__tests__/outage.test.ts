import { describe, expect, it } from 'vitest'

import { parseOutageWindows } from '../deviceCapabilities'

describe('parseOutageWindows', () => {
  it('returns empty list for blank input', () => {
    expect(parseOutageWindows('')).toEqual({ windows: [] })
    expect(parseOutageWindows('   ')).toEqual({ windows: [] })
  })

  it('parses single and comma/space-separated outage intervals', () => {
    expect(parseOutageWindows('90:105')).toEqual({
      windows: [{ start_s: 90, end_s: 105 }],
    })
    expect(parseOutageWindows('30:45, 90:105; 120.5:130')).toEqual({
      windows: [
        { start_s: 30, end_s: 45 },
        { start_s: 90, end_s: 105 },
        { start_s: 120.5, end_s: 130 },
      ],
    })
  })

  it('rejects malformed or inverted windows', () => {
    expect(parseOutageWindows('bad').error).toBeTruthy()
    expect(parseOutageWindows('90:90').error).toBeTruthy()
    expect(parseOutageWindows('105:90').error).toBeTruthy()
    expect(parseOutageWindows('-5:10').error).toBeTruthy()
  })
})
