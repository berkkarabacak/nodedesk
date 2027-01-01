import { describe, expect, it } from 'vitest'
import { job } from '../dev/pretend'
import { movingSpeed, Pace, transferEstimate, transferTime, TransferSpeeds } from './speed'

const last = (...times: number[]) => {
  const pace = new Pace()
  return times.map(ms => pace.add(ms)).at(-1)
}

it('says how quick a connection usually is, and not how quick its last answer was', () => {
  expect(last(20, 30, 25)).toBe('good')
  expect(last(20, 30, 25, 900)).toBe('good')
  expect(last(200, 210, 190)).toBe('slow')
  expect(last(150, 150, 150)).toBe('slow')
  expect(last(400, 500, 600, 20)).toBe('verySlow')
})

it('waits for three answers, and begins anew after a break', () => {
  expect(last(900, 900)).toBe('good')
  const pace = new Pace()
  for (let n = 0; n < 5; n++) pace.add(900)
  pace.forget()
  expect(pace.add(900)).toBe('good')
})

describe('The estimate before files are copied', () => {
  it('rounds less than a minute, minutes, and hours', () => {
    expect([0, 30, 59.9].map(transferTime)).toEqual(['less than a minute', 'less than a minute', 'less than a minute'])
    expect([60, 89, 90, 3540].map(transferTime)).toEqual(['about a minute', 'about a minute', 'about 2 minutes', 'about 59 minutes'])
    expect([3599, 3600, 5400, 7200].map(transferTime)).toEqual(['about an hour', 'about an hour', 'about 2 hours', 'about 2 hours'])
  })

  it('says one file or many files with their known size', () => {
    expect(transferEstimate([{ size: 48e3 }])).toBe('1 file, 48 KB')
    const files = Array.from({ length: 12 }, () => ({ size: 3.4e9 / 12 }))
    expect(transferEstimate(files, 3.4e9 / 360)).toBe('12 files, 3.4 GB, about 6 minutes')
  })

  it('leaves out size and time when a folder size is unknown', () => {
    const items = [{ folder: true, size: 0 }, { size: 1 }, { size: 2 }, { size: 3 }]
    expect(transferEstimate(items, 1)).toBe('1 folder and 3 files')
    expect(transferEstimate([{ folder: true, size: 0 }, { folder: true, size: 0 }], 1)).toBe('2 folders')
  })

  it('shows no time without a usable speed', () => {
    expect(transferEstimate([{ size: 600 }], 0)).toBe('1 file, 600 bytes')
    expect(transferEstimate([{ size: 600 }], -1)).toBe('1 file, 600 bytes')
    expect(transferTime(-1)).toBe('')
  })

  it('suggests a cable only over both limits', () => {
    expect(transferEstimate([{ size: 12e9 }], 1e6)).toBe('1 file, 12 GB, about 3 hours. A cable would be faster.')
    expect(transferEstimate([{ size: 10e9 }], 1e6)).not.toContain('A cable')
    expect(transferEstimate([{ size: 10e9 + 1 }], (10e9 + 1) / 600)).not.toContain('A cable')
  })
})

describe('The speed of transfers with a PC', () => {
  it('comes from the bytes and time that are left', () => {
    expect(movingSpeed(job({ size: 2000, bytes: 700, left: 130 }))).toBe(10)
    expect(movingSpeed(job({ left: null }))).toBe(0)
    expect(movingSpeed(job({ left: 0 }))).toBe(0)
    expect(movingSpeed(job({ state: 'waiting' }))).toBe(0)
  })

  it('remembers the last measurement after the transfer, but not across a PC', () => {
    const speeds = new TransferSpeeds()
    speeds.add([job({ size: 2000, bytes: 700, left: 130 })])
    expect(speeds.get('office')).toBe(10)
    expect(speeds.get('other')).toBe(0)
    speeds.add([job({ size: 2000, bytes: 700, left: 260 })])
    expect(speeds.get('office', [])).toBe(5)
    expect(speeds.get('office', [job({ left: null })])).toBe(0)
    speeds.forget()
    expect(speeds.get('office')).toBe(0)
  })
})
