import { ArrowDownToLine } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useAttempt } from '../../components/attempt'
import { Button, buttonLook } from '../../components/parts'
import { update, WEBSITE, type Update as State } from '../../lib/remote'

/** Newer versions are installed by themselves. This says so and lets somebody do it at once. */
export function Update({ className }: { className: string }) {
  const { problem, busy, attempt, setProblem } = useAttempt()
  const now = useUpdate()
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
  const said = now.state === 'failed' ? '' : problem
  return (
    <div className={`flex min-h-14 flex-wrap items-center justify-end gap-x-4 border-line py-2 pl-5 pr-3 text-[13px] text-quiet ${className}`}>
      <ArrowDownToLine aria-hidden="true" size={18} className="mx-[11px] shrink-0" />
      <p role="status" className={`flex-1 basis-52 text-balance ${said ? 'text-fail' : ''}`}>{said || text}</p>
      {now.state === 'ready' && <Button look="text" busy={busy} className="!text-accent" onClick={() => attempt(update.install)}>Update now</Button>}
      {now.state === 'failed' && <a href={WEBSITE} target="_blank" rel="noreferrer" className={buttonLook('text', '!text-accent')}>Get it from the website</a>}
    </div>
  )
}

function useUpdate(): State | null {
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
