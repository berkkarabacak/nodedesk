import { Info, Laptop, TriangleAlert, WifiOff, X, type LucideIcon } from 'lucide-react'
import { useEffect, useState, type ReactNode } from 'react'
import { useAttempt } from '../../components/attempt'
import { useFocusKept } from '../../components/focus'
import { Button, Icon } from '../../components/parts'
import { choices, thisPc, type Choices, type Remote } from '../../lib/remote'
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
  const lid = useLid(remote)
  const kept = useFocusKept()
  const line: Line | null = problem ? { tone: 'fail', icon: TriangleAlert, text: problem, end: <Dismiss onClick={onClose} /> }
    : why ? { icon: Info, text: why, end: <Dismiss onClick={onClose} /> }
    : offline ? {
        tone: 'warn', icon: WifiOff,
        text: `This PC has no internet connection.${remote.access ? ' Your devices can connect again as soon as it is back.' : ''}`,
      }
    : update ?? lid
  return (
    <div role="status" id="news" className="shrink-0" {...kept}>
      {line && <div className="mb-3"><Notice {...line} /></div>}
    </div>
  )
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

/** Undefined until the native half has answered, and null if it cannot keep anything. */
function useChoices(): Choices | null | undefined {
  const [kept, setKept] = useState<Choices | null>()
  useEffect(() => {
    let here = true
    const tell = (next: Choices | null) => here && setKept(next)
    const listening = choices.onChange(tell)
    void listening.then(choices.status).then(tell, () => tell(null))
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [])
  return kept
}

const Dismiss = ({ onClick }: { onClick: () => void }) => <Icon icon={X} label="Dismiss" onClick={onClick} />
