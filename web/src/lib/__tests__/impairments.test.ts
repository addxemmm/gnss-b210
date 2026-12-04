import { describe, expect, it } from 'vitest'
import {
  activeImpairmentCount,
  firstImpairmentError,
  splitList,
  validateJammer,
  validateMaskSector,
  validateMultipath,
  type ImpairmentState,
} from '../impairments'

const off: ImpairmentState = {
  elevCn0Model: 'off',
  maskSectors: [],
  multipath: '',
  jammers: [],
}

describe('validateMaskSector', () => {
  it('accepts AZ1:AZ2:MIN_ELEV_DEG within 0-360 / 0-90', () => {
    expect(validateMaskSector('330:30:40')).toBeNull()
    expect(validateMaskSector(' 0:360:90 ')).toBeNull()
  })

  it('rejects malformed or out-of-range sectors', () => {
    expect(validateMaskSector('')).toMatch(/不能为空/)
    expect(validateMaskSector('330:30')).toMatch(/3 段/)
    expect(validateMaskSector('a:30:40')).toMatch(/数字/)
    expect(validateMaskSector('361:30:40')).toMatch(/0–360/)
    expect(validateMaskSector('330:30:91')).toMatch(/0–90/)
  })
})

describe('validateMultipath', () => {
  it('treats an empty value as disabled and accepts a valid triplet', () => {
    expect(validateMultipath('')).toBeNull()
    expect(validateMultipath('0.5:6:0.2')).toBeNull()
    expect(validateMultipath('0.5:0:-0.4')).toBeNull()
  })

  it('rejects wrong arity, non-numeric, non-positive delay or negative attenuation', () => {
    expect(validateMultipath('0.5:6')).toMatch(/3 段/)
    expect(validateMultipath('0.5:x:0.2')).toMatch(/数字/)
    expect(validateMultipath('0:6:0.2')).toMatch(/> 0 chip/)
    expect(validateMultipath('0.5:-1:0.2')).toMatch(/≥ 0 dB/)
  })
})

describe('validateJammer', () => {
  it('accepts cw/band entries with a positive time window', () => {
    expect(validateJammer('band:0:18:45:65')).toBeNull()
    expect(validateJammer('cw:1250.5:12:20:40.5')).toBeNull()
  })

  it('rejects bad kind, arity, numbers and windows', () => {
    expect(validateJammer('')).toMatch(/不能为空/)
    expect(validateJammer('noise:0:18:45:65')).toMatch(/cw 或 band/)
    expect(validateJammer('band:0:18:45')).toMatch(/5 段/)
    expect(validateJammer('band:x:18:45:65')).toMatch(/数字/)
    expect(validateJammer('band:0:18:-1:65')).toMatch(/≥ 0/)
    expect(validateJammer('band:0:18:65:65')).toMatch(/大于起始秒/)
  })
})

describe('impairment aggregate helpers', () => {
  it('counts every non-default field', () => {
    expect(activeImpairmentCount(off)).toBe(0)
    expect(
      activeImpairmentCount({
        elevCn0Model: 'hemisphere',
        maskSectors: ['330:30:40'],
        multipath: '0.5:6:0.2',
        jammers: ['cw:0:18:10:20', 'band:0:18:30:40'],
      }),
    ).toBe(5)
    expect(activeImpairmentCount({ ...off, multipath: '   ' })).toBe(0)
  })

  it('reports the first blocking error with an index', () => {
    expect(firstImpairmentError(off)).toBeNull()
    expect(
      firstImpairmentError({ ...off, maskSectors: ['330:30:40', '999:0:0'] }),
    ).toMatch(/第 2 个扇区/)
    expect(firstImpairmentError({ ...off, multipath: '0:1:0' })).toMatch(/> 0 chip/)
    expect(
      firstImpairmentError({ ...off, jammers: ['band:0:18:10:20', 'bad'] }),
    ).toMatch(/第 2 个干扰/)
  })

  it('splits comma / Chinese-comma / newline lists and trims blanks', () => {
    expect(splitList('330:30:40, 90:120:15\n0:10:5，')).toEqual([
      '330:30:40',
      '90:120:15',
      '0:10:5',
    ])
    expect(splitList('  , \n ')).toEqual([])
  })
})
