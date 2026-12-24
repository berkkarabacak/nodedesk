import { Settings as Gear } from 'lucide-react'
import { useEffect } from 'react'
import { Button, Mark, Sheet, Spinner } from '../components/parts'
import { thisPc, type Remote } from '../lib/remote'
import { Devices, type Pc } from './home/Devices'
import { SignIn } from './home/SignIn'
import { ThisPc } from './home/ThisPc'

type Props = {
  remote: Remote | null
  /** This PC has had no internet for a while. */
  offline: boolean
  /** Somebody can see this window. */
  showing: boolean
  onSettings: () => void
  onOpen: (pc: Pc) => void
}

export default function Home({ remote, offline, showing, onSettings, onOpen }: Props) {
  const signedIn = remote?.account.state === 'in'
  useEffect(() => {
    if (!signedIn || !showing) return
    void thisPc.looking(true).catch(() => {})
    return () => void thisPc.looking(false).catch(() => {})
  }, [signedIn, showing])

  return (
    <Sheet header={<>
      <Mark />
      <span className="mr-auto text-base font-semibold">NodeDesk</span>
      <Button look="text" onClick={onSettings} className="-mr-3.5"><Gear aria-hidden="true" size={17} />Settings</Button>
    </>}>
      {!remote
        ? <p role="status" className="flex animate-late items-center justify-center gap-3 pt-32 text-quiet"><Spinner />NodeDesk is starting…</p>
        : signedIn
          ? <main className="space-y-6 pt-1">
              <ThisPc remote={remote} offline={offline} />
              <Devices remote={remote} offline={offline} onOpen={onOpen} />
            </main>
          : <SignIn key={remote.account.state} now={remote.account} />}
    </Sheet>
  )
}
