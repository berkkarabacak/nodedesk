import { Clock, MonitorSmartphone } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useAttempt } from '../components/attempt'
import { useFocusKept } from '../components/focus'
import { Group } from '../components/Group'
import { Button, Page } from '../components/parts'
import { visits, type Visit } from '../lib/remote'
import { NO_VISITS, STAYS_HERE, visited } from '../lib/words'

/** Which devices used this PC, and when. */
export default function Visits({ onBack }: { onBack: () => void }) {
  const [all, setAll] = useState<Visit[] | null>(null)
  const { problem, busy, attempt } = useAttempt()
  const kept = useFocusKept()
  useEffect(() => {
    let here = true
    const tell = (next: Visit[]) => here && setAll(next)
    const listening = visits.onChange(tell)
    void listening.then(visits.status).then(tell, () => {})
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [])

  return (
    <Page title="Past connections" onBack={onBack}>
      {all && (
        <section aria-label="Past connections" {...kept}>
          <div className="mb-1.5 flex flex-wrap items-center justify-end gap-x-4">
            <p className="mr-auto max-w-[64ch] text-pretty text-soft">{all.length ? STAYS_HERE : NO_VISITS}</p>
            {all.some(({ here }) => !here) && <Button look="text" busy={busy} onClick={() => attempt(visits.clear)} className="!px-3">Clear</Button>}
          </div>
          <p role="status" className="text-pretty text-fail [&:not(:empty)]:mb-2">{problem}</p>
          {all.length > 0 && <Group list>{all.map(visit => <Line key={`${visit.id} ${visit.from}`} visit={visit} />)}</Group>}
        </section>
      )}
    </Page>
  )
}

function Line({ visit }: { visit: Visit }) {
  const Sign = visit.here ? MonitorSmartphone : Clock
  return (
    <li className="flex min-h-[60px] items-center gap-3 border border-transparent bg-card py-2 pl-4 pr-3">
      <span aria-hidden="true" className={`grid h-9 w-9 shrink-0 place-items-center rounded-key ${visit.here ? 'bg-accent-deep text-accent' : 'bg-high text-soft'}`}><Sign size={18} /></span>
      <div className="min-w-0 flex-1">
        <p title={visit.name} className="truncate font-semibold">{visit.name}</p>
        <p className={`text-note ${visit.here ? 'text-accent' : 'text-quiet'}`}>{visited(visit)}</p>
      </div>
    </li>
  )
}
