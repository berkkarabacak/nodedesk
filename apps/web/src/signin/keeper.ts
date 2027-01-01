import { endConnections } from '../native/remote'
import { HOUR, type SignIn, type Yes } from './access'

/** Google must still accept the delete request. */
const BEFORE_EXPIRY = 60_000

/** Holds one yes, and ends every connection when it is taken back or becomes too old. */
export class Keeper {
  private grant: Yes | null = null
  private timer: ReturnType<typeof setTimeout> | null = null
  private generation = 0

  constructor(
    private readonly onEnd: () => void,
    private readonly onDeadline: (until: number, token: string) => void,
    private readonly now: () => number = Date.now,
  ) {}

  get token(): string | null {
    if (this.grant && this.grant.until <= this.now()) this.end()
    return this.grant?.token ?? null
  }

  get until(): number {
    return this.grant?.until ?? 0
  }

  async yes(signIn: SignIn): Promise<void> {
    const generation = this.generation
    const yes = await signIn.yes()
    if (generation === this.generation) this.accept(yes)
  }

  accept(yes: Yes): void {
    this.clearTimer()
    const now = this.now()
    const until = Math.min(yes.until, now + HOUR)
    const cleanupAt = yes.until < now + HOUR ? Math.max(now, until - BEFORE_EXPIRY) : until
    this.grant = { token: yes.token, until }
    this.onDeadline(until, yes.token)
    this.timer = setTimeout(() => this.end(), Math.max(0, cleanupAt - now))
  }

  listen(target: Window): () => void {
    const end = () => this.end(true)
    target.addEventListener('pagehide', end)
    return () => target.removeEventListener('pagehide', end)
  }

  end(keepalive = false): void {
    this.generation++
    this.clearTimer()
    this.grant = null
    this.onDeadline(0, '')
    endConnections(keepalive)
    this.onEnd()
  }

  private clearTimer(): void {
    if (this.timer !== null) clearTimeout(this.timer)
    this.timer = null
  }
}
