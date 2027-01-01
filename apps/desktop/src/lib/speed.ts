import type { Item, PostJob } from './remote'
import { amount } from './words'

export type Speed = 'good' | 'slow' | 'verySlow'

/** From so many milliseconds to the other PC and back on. The same numbers as on the phone. */
const SLOW = 150
const VERY_SLOW = 400

/** How quick a connection is, from the last times that were measured. */
export class Pace {
  private times: number[] = []

  add(ms: number): Speed {
    this.times = [...this.times.slice(-4), ms]
    // One slow answer does not make a slow connection.
    if (this.times.length < 3) return 'good'
    const usual = [...this.times].sort((a, b) => a - b)[this.times.length >> 1]
    return usual < SLOW ? 'good' : usual < VERY_SLOW ? 'slow' : 'verySlow'
  }

  forget() {
    this.times = []
  }
}

/** Bytes a second, from what the native half says is left of a running transfer. */
export function movingSpeed({ state, bytes, size, left }: Pick<PostJob, 'state' | 'bytes' | 'size' | 'left'>): number {
  if (state !== 'moving' || left === null || left <= 0 || size <= bytes) return 0
  const speed = (size - bytes) / left
  return Number.isFinite(speed) && speed > 0 ? speed : 0
}

/** The last measured speed of each PC. It lives only as long as this app. */
export class TransferSpeeds {
  private byPc = new Map<string, number>()

  add(jobs: readonly PostJob[]) {
    for (const job of jobs) {
      const speed = movingSpeed(job)
      if (speed > 0) this.byPc.set(job.with.id, speed)
    }
  }

  get(pc: string, jobs: readonly PostJob[] = []): number {
    const running = jobs.filter(job => job.with.id === pc && job.state === 'moving').at(-1)
    return running ? movingSpeed(running) : this.byPc.get(pc) ?? 0
  }

  forget() {
    this.byPc.clear()
  }
}

export const transferSpeeds = new TransferSpeeds()

/** A rounded duration for a transfer that has not begun yet. */
export function transferTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return ''
  if (seconds < 60) return 'less than a minute'
  const minutes = Math.round(seconds / 60)
  if (minutes < 60) return minutes === 1 ? 'about a minute' : `about ${minutes} minutes`
  const hours = Math.round(seconds / 3600)
  return hours === 1 ? 'about an hour' : `about ${hours} hours`
}

const counted = (count: number, noun: string) => `${count} ${noun}${count === 1 ? '' : 's'}`

/** What is marked, how large it is, and how long it may take. A folder has no known size here. */
export function transferEstimate(items: readonly Pick<Item, 'folder' | 'size'>[], speed = 0): string {
  if (!items.length) return ''
  const folders = items.filter(item => item.folder).length
  const files = items.length - folders
  const what = folders && files ? `${counted(folders, 'folder')} and ${counted(files, 'file')}` : counted(folders || files, folders ? 'folder' : 'file')
  if (folders) return what
  const size = items.reduce((sum, item) => sum + item.size, 0)
  const seconds = Number.isFinite(speed) && speed > 0 ? size / speed : null
  const time = seconds === null ? '' : transferTime(seconds)
  const summary = [what, amount(size), time].filter(Boolean).join(', ')
  return `${summary}${seconds !== null && size > 10_000_000_000 && seconds > 600 ? '. A cable would be faster.' : ''}`
}
