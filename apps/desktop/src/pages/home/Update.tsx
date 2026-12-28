import { ArrowDownToLine } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useAttempt } from '../../components/attempt'
import { Button, buttonLook } from '../../components/parts'
import { update, WEBSITE, type Update as State } from '../../lib/remote'
import { Notice, type Line } from './Notice'

/** Newer versions are installed by themselves. This says so and lets somebody do it at once. Null if there is nothing to say. */
export function useUpdate(): Line | null {
  const { problem, busy, attempt, setProblem } = useAttempt()
  const now = useNews()
  // What went wrong stays until something new happens.
  useEffect(() => {
    if (now?.state === 'ready' || now?.state === 'installing') setProblem('')
  }, [now?.state, setProblem])
  // The bad news comes a moment after the end of the attempt.
  if (!now || (now.state === 'none' && !problem && !busy)) return null
  const text = {
    none: '',
    ready: `NodeDesk ${now.version} is ready. It is installed as soon as nobody uses NodeDesk.`,
    installing: `NodeDesk ${now.version} is being installed. This window closes and comes back by itself.`,
    failed: `NodeDesk ${now.version} could not be installed by itself.`,
  }[now.state]
  const failed = now.state === 'failed'
  return {
    tone: failed || problem ? 'fail' : 'plain', icon: ArrowDownToLine, text: failed ? text : problem || text,
    end: now.state === 'ready' ? <Button look="text" busy={busy} className="!px-3 !text-accent" onClick={() => attempt(update.install)}>Update now</Button>
      : failed ? <a href={WEBSITE} target="_blank" rel="noreferrer" className={buttonLook('text', '!px-3 !text-fail')}>Get it from the website</a>
      : undefined,
  }
}

/** The same for the page of somebody who is not signed in. */
export function Update({ className }: { className: string }) {
  const line = useUpdate()
  return <div role="status">{line && <div className={className}><Notice {...line} /></div>}</div>
}

function useNews(): State | null {
  const [now, setNow] = useState<State | null>(null)
  useEffect(() => {
    let here = true
    const tell = (next: State) => here && setNow(next)
    const listening = update.onChange(tell)
    void listening.then(update.status).then(tell, () => {})
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [])
  return now
}
