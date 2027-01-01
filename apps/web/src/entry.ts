import { tidy } from './list'
import type { GoogleDrive } from './signin/google'

export type Leave = (keepalive: boolean) => Promise<void>

/** The name that somebody at the PC can understand without a product list. */
export function browserName(agent = navigator.userAgent): string {
  if (agent.includes('Windows')) return tidy('Browser on Windows')
  if (agent.includes('Android')) return tidy('Browser on Android')
  return 'Browser'
}

/** Creates one temporary entry for each new key, and deletes it once when it is over. */
export class Entry {
  private token = ''
  private tokenUntil = 0

  constructor(private drive: GoogleDrive, private readonly now: () => number = Date.now) {}

  use(drive: GoogleDrive): void {
    this.drive = drive
  }

  configure(token: string, until: number): void {
    this.token = token
    this.tokenUntil = until
  }

  async enter(id: string, until: number): Promise<Leave> {
    if (!/^[0-9a-f]{64}$/.test(id) || !Number.isFinite(until)) throw new Error('failed')
    const now = Math.floor(this.now() / 1000)
    const end = Math.min(Math.floor(until / 1000), Math.floor(this.tokenUntil / 1000), now + 60 * 60)
    if (!this.token || end <= now) throw new Error('ended')
    const token = this.token
    const file = await this.drive.create(token, { browser: id, name: browserName(), until: String(end) })
    let left = false
    return async keepalive => {
      if (left) return
      left = true
      await this.drive.remove(token, file, keepalive)
    }
  }
}
