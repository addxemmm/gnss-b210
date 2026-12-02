import { describe, expect, it } from 'vitest'
import { ApiError } from '../api'
import { sessionConflictFrom } from '../../hooks/useQuickRunner'

describe('session conflict handling', () => {
  it('extracts the active session from a 409 session_active body', () => {
    const error = new ApiError(
      409,
      {
        reason: 'session_active',
        message: 'another session owns the transmitter',
        active_session: {
          id: 's_120000',
          signal: 'Multi L1 (GPS+GAL+QZSS)',
          state: 'transmitting',
          started_at: '2026-12-02T12:00:00+00:00',
          tx_running: true,
        },
      },
      'HTTP 409',
    )
    expect(sessionConflictFrom(error)).toMatchObject({
      id: 's_120000',
      signal: 'Multi L1 (GPS+GAL+QZSS)',
      state: 'transmitting',
      started_at: '2026-12-02T12:00:00+00:00',
    })
  })

  it('ignores 409s that are not session conflicts', () => {
    const error = new ApiError(409, { reason: 'session_mismatch' }, 'HTTP 409')
    expect(sessionConflictFrom(error)).toBeNull()
  })

  it('ignores other API errors and plain errors', () => {
    expect(sessionConflictFrom(new ApiError(500, 'boom', 'boom'))).toBeNull()
    expect(sessionConflictFrom(new Error('network'))).toBeNull()
  })

  it('tolerates a 409 without an active_session payload', () => {
    const error = new ApiError(409, { reason: 'session_active' }, 'HTTP 409')
    expect(sessionConflictFrom(error)).toEqual({})
  })
})
