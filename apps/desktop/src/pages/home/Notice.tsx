import { Info, Laptop, Mic, ShieldCheck, TriangleAlert, WifiOff, X, type LucideIcon } from 'lucide-react'
import { useEffect, useState, type ReactNode } from 'react'
import { useAttempt } from '../../components/attempt'
import { useFocusKept } from '../../components/focus'
import { Button, Icon } from '../../components/parts'
import { useChoices } from '../../lib/choices'
import { admin, cable, choices, thisPc, type Remote } from '../../lib/remote'
import { ADMIN, HEAR } from '../../lib/words'
import { useUpdate } from './Update'

export type Line = { tone?: 'plain' | 'warn' | 'fail'; icon: LucideIcon; text: string; end?: ReactNode }
const tones = { plain: 'bg-card text-soft', warn: 'bg-warn-deep text-warn', fail: 'bg-fail-deep text-fail' }

/** What it stands in has the role `status` and is there before it: only what comes into such a place is read out for sure. */
export function Notice({ tone = 'plain', icon: Symbol, text, end }: Line) {
  return (
    <div className={`flex min-h-12 flex-wrap items-center justify-end gap-x-3 rounded-tile border border-transparent py-1 pl-4 pr-1.5 ${tones[tone]}`}>
      <Symbol aria-hidden="true" size={18} className="shrink-0" />
      <p className="min-w-0 flex-1 basis-60 text-pretty py-1.5">{text}</p>
      {end && <div className="flex shrink-0 items-center">{end}</div>}
    </div>
  )
}

type Props = {
  remote: Remote
  offline: boolean
  /** What went wrong just now. */
  problem: string
  /** Why files cannot go to the PC whose grey button somebody pressed. */
  why: string | null
  onClose: () => void
}

/** What needs a look now: one line below the title, and only the most important one. */
export function TheOneLine({ remote, offline, problem, why, onClose }: Props) {
  const update = useUpdate()
  const rights = useAdmin()
  const lid = useLid(remote)
  const hear = useHear(remote)
  const kept = useFocusKept()
  const line: Line | null = problem ? { tone: 'fail', icon: TriangleAlert, text: problem, end: <Dismiss onClick={onClose} /> }
    : why ? { icon: Info, text: why, end: <Dismiss onClick={onClose} /> }
    : offline ? {
        tone: 'warn', icon: WifiOff,
        text: `This PC has no internet connection.${remote.access ? ' Your devices can connect again as soon as it is back.' : ''}`,
      }
    : rights ?? update ?? lid ?? hear
  return (
    <div role="status" id="news" className="shrink-0" {...kept}>
      {line && <div className="mb-[var(--gap)]"><Notice {...line} /></div>}
    </div>
  )
}

/** Long enough to read why Windows is about to ask. */
const READ = 1500

/** Programs that run as administrator and the lock screen work from other devices without a visit to the settings.
 *  Windows has to approve it once, and that question must not come out of nowhere: only while somebody has this page in front. */
function useAdmin(): Line | null {
  const [state, setState] = useState<'quiet' | 'both' | 'lock' | 'lid' | 'refused'>('quiet')
  useEffect(() => {
    let looking = false
    async function look() {
      if (looking || !document.hasFocus()) return
      looking = true
      const what = await admin.first().catch(() => null)
      if (what === null) return void (looking = false)
      setState(what)
      // Also if somebody leaves this page meanwhile, because it does not come back by itself.
      setTimeout(() => admin.all(what === 'both').then(() => setState('quiet'), () => setState(what === 'lid' ? 'quiet' : 'refused')), READ)
    }
    void look()
    window.addEventListener('focus', look)
    return () => window.removeEventListener('focus', look)
  }, [])
  if (state === 'quiet') return null
  if (state !== 'refused') return { icon: ShieldCheck, text: ADMIN.asking[state] }
  return { icon: Info, text: ADMIN.refused, end: <Dismiss onClick={() => setState('quiet')} /> }
}

/** How to undo it stands in the settings too. */
export const LID_DONE = 'This PC now stays on with the lid closed while it is plugged in. To undo this, open Control Panel, then Power Options, then "Choose what closing the lid does".'

function useLid({ access, lidSleeps }: Remote): Line | null {
  const { problem, busy, attempt } = useAttempt()
  const [asked, setAsked] = useState(false)
  const kept = useChoices()
  const sleeps = access && lidSleeps
  // Another program or power plan can change it back while this is open.
  if (asked && !sleeps) return { icon: Laptop, text: LID_DONE, end: <Dismiss onClick={() => setAsked(false)} /> }
  if (!sleeps || kept === undefined || kept?.lidRead) return null
  return {
    tone: problem ? 'fail' : 'plain', icon: Laptop,
    text: problem || 'When you close the lid, this PC sleeps and your devices cannot reach it.',
    end: <>
      <Button look="text" busy={busy} className="!px-3 !text-accent" onClick={async () => setAsked(await attempt(thisPc.lid))}>Keep it on while plugged in</Button>
      {/* A cross that is forgotten would be worse than none. */}
      {kept && <Dismiss onClick={() => attempt(() => choices.change({ lidRead: true }))} />}
    </>,
  }
}

/** Programs here can only hear a phone after somebody has set that up. It is offered until the person closes it. */
function useHear({ devices, connected }: Remote): Line | null {
  const { problem, busy, attempt } = useAttempt()
  const [state, setState] = useState('none')
  const [asked, setAsked] = useState(false)
  const kept = useChoices()
  // The phone may have set it up itself meanwhile.
  const here = connected.length
  useEffect(() => void cable.status().then(setState, () => {}), [here])
  if (asked) return { icon: Mic, text: HEAR[1], end: <Dismiss onClick={() => setAsked(false)} /> }
  if (state !== 'possible' || !kept || kept.hearRead || !devices.some(({ platform }) => platform === 'android')) return null
  async function setUp() {
    if (!await attempt(cable.setUp)) return
    setAsked(true)
    setState('there')
  }
  return {
    tone: problem ? 'fail' : 'plain', icon: Mic, text: problem || HEAR[0],
    end: <>
      <Button look="text" busy={busy} className="!px-3 !text-accent" onClick={setUp}>Set it up</Button>
      <Dismiss onClick={() => attempt(() => choices.change({ hearRead: true }))} />
    </>,
  }
}

const Dismiss = ({ onClick }: { onClick: () => void }) => <Icon icon={X} label="Dismiss" onClick={onClick} />
