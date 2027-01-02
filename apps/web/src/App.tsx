import { Monitor } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import Viewer from '@desktop/pages/Viewer'
import { Button, Tile } from '@desktop/components/parts'
import { useChoices } from '@desktop/lib/choices'
import { useFullScreen } from '@desktop/lib/fullscreen'
import { nothing, turn, type Turn } from '@desktop/lib/tabs'
import { Mark } from './Mark'
import { readPcs, type Pc } from './list'
import { inFront, setEntryDrive, setEntryUntil } from './native/remote'
import { type SignIn } from './signin/access'
import { Keeper } from './signin/keeper'
import { signInHere } from './signin'

type Props = {
  access?: SignIn
  read?: typeof readPcs
}

export default function App({ access: given, read: givenRead }: Props) {
  const [access, setAccess] = useState<SignIn | null>(given ?? null)
  const [read, setRead] = useState<typeof readPcs>(() => givenRead ?? readPcs)
  const [inside, setInside] = useState(false)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')
  const [pcs, setPcs] = useState<Pc[]>([])
  const [asking, setAsking] = useState(false)
  const [tabs, setTabs] = useState(nothing)
  const [barOpen, setBarOpen] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const open = tabs.open[0]
  const watching = !!open
  const full = useFullScreen(root, watching && inside, true)
  const kept = useChoices()
  const [keeper] = useState(() => new Keeper(() => {
    setInside(false)
    setPcs([])
    setTabs(nothing)
    setBusy(false)
  }, setEntryUntil))

  useEffect(() => {
    if (given && givenRead) return
    let here = true
    void signInHere().then(next => {
      if (!here) return
      setEntryDrive(next.drive)
      if (!given) setAccess(next.access)
      if (!givenRead) setRead(() => next.read)
    })
    return () => { here = false }
  }, [given, givenRead])

  useEffect(() => keeper.listen(window), [keeper])
  useEffect(() => { void inFront(open?.tab ?? 0) }, [open?.tab])

  useEffect(() => {
    if (!inside || watching) return
    let here = true
    let working = false
    const load = async () => {
      const token = keeper.token
      if (!token || working) return
      working = true
      setAsking(true)
      try {
        const next = await read(token)
        if (here) {
          setPcs(next)
          setProblem('')
        }
      } catch (error) {
        if (!here) return
        if (error instanceof Error && error.message === 'ended') keeper.end()
        else setProblem('The list could not be read. Try again in a moment.')
      } finally {
        if (here) setAsking(false)
        working = false
      }
    }
    void load()
    const timer = setInterval(load, 15_000)
    window.addEventListener('online', load)
    return () => {
      here = false
      clearInterval(timer)
      window.removeEventListener('online', load)
    }
  }, [inside, watching, keeper, read])

  async function yes() {
    if (!access?.configured || busy) return
    setBusy(true)
    setProblem('')
    try {
      await keeper.yes(access)
      if (keeper.token) setInside(true)
    } catch (error) {
      setProblem(error instanceof Error && error.message === 'cancelled'
        ? 'You are not signed in yet.'
        : 'Signing in did not work. Try again in a moment.')
    } finally {
      setBusy(false)
    }
  }

  const change = useCallback((what: Turn) => setTabs(old => turn(old, what)), [])
  const choose = (pc: Pc) => setTabs(old => turn({ ...old, open: [], front: 0 }, { t: 'open', pc }))
  const list = () => setTabs(old => ({ ...old, open: [], front: 0 }))

  if (!inside) {
    return (
      <main ref={root} className="grid h-full place-items-center overflow-y-auto bg-ground p-6 text-ink">
        <section className="w-full max-w-md space-y-6 rounded-card border border-line bg-card p-7 shadow-over">
          <div className="flex items-center gap-3"><Mark /><h1 className="font-display text-title">NodeDesk</h1></div>
          <div className="space-y-2">
            <h2 className="text-name font-semibold">Control your PCs from this browser</h2>
            <p className="text-soft">Sign in with the same Google account as on your PCs.</p>
          </div>
          <p className="rounded-key bg-low p-4 text-soft">
            Whoever controls this computer can see your screen and what you type, including your password at Google.
          </p>
          <p className="text-note text-quiet">Your yes lasts at most one hour. Nothing is kept when this tab closes.</p>
          {access && !access.configured && <p role="status" className="text-warn">This page is not ready yet.</p>}
          {problem && <p role="alert" className="text-fail">{problem}</p>}
          <Button look="main" busy={busy} off={access && !access.configured ? 'This page is not ready yet.' : undefined} onClick={yes} className="w-full">
            {busy ? 'Signing in…' : 'Sign in with Google'}
          </Button>
        </section>
      </main>
    )
  }

  if (!open) {
    return (
      <main ref={root} className="h-full overflow-y-auto bg-ground text-ink">
        <div className="mx-auto w-full max-w-3xl p-5 two:p-8">
          <header className="mb-8 flex items-center gap-3">
            <Mark />
            <h1 className="flex-1 font-display text-title">Your PCs</h1>
            <Button look="text" onClick={() => keeper.end()}>Sign out</Button>
          </header>
          <p className="mb-5 text-soft">Choose a PC to control it. Your temporary access ends within one hour.</p>
          {problem && <p role="alert" className="mb-4 text-fail">{problem}</p>}
          {asking && <p role="status" className="mb-4 text-quiet">Looking for your PCs…</p>}
          {!asking && !pcs.length && !problem && <p className="rounded-card bg-card p-6 text-soft">No PCs are in your list yet.</p>}
          <ul className="m-0 grid list-none gap-3 p-0 two:grid-cols-2">
            {pcs.map(pc => (
              <li key={pc.id}>
                <button type="button" onClick={() => choose(pc)} className="flex w-full items-center gap-4 rounded-card border border-line bg-card p-4 text-left hover:bg-high">
                  <Tile icon={Monitor} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-name font-semibold">{pc.name}</span>
                    <span className="text-note text-quiet">Connect</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      </main>
    )
  }

  return (
    <div ref={root} className="relative h-full bg-ground text-ink">
      <Viewer
        browser tab={open.tab} pc={open.pc} front showing several={false} screen={full} barOpen={barOpen} onBar={setBarOpen}
        kept={kept} turn={change} handed={false} out={null}
        tabs={<div className="flex shrink-0 items-center"><Button look="text" onClick={list}>Your PCs</Button><Button look="text" onClick={() => keeper.end()}>Sign out</Button></div>}
      />
    </div>
  )
}

