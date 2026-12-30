import { Settings as Gear } from 'lucide-react'
import { useEffect, useLayoutEffect, useState } from 'react'
import { Button, Spinner, Title } from '../components/parts'
import { thisPc, type Remote } from '../lib/remote'
import type { Pc } from '../lib/tabs'
import { FIND, grey, WELCOME } from '../lib/words'
import { Devices } from './home/Devices'
import { useMove } from './home/Move'
import { Nobody } from './home/Nobody'
import { TheOneLine } from './home/Notice'
import { SignIn } from './home/SignIn'
import { ThisPc } from './home/ThisPc'

/** From so many devices on, a field helps to find one. As on the phone. */
const MANY = 8

type Props = {
  remote: Remote | null
  /** This PC has had no internet for a while. */
  offline: boolean
  /** Somebody can see this window. */
  showing: boolean
  onSettings: () => void
  /** The ids of the PCs that have a tab. */
  open: string[]
  onOpen: (pc: Pc) => void
  onFolders: (pc: Pc) => void
}

export default function Home({ remote, offline, showing, onSettings, open, onOpen, onFolders }: Props) {
  const signedIn = remote?.account.state === 'in'
  useEffect(() => {
    if (!signedIn || !showing) return
    void thisPc.looking(true).catch(() => {})
    return () => void thisPc.looking(false).catch(() => {})
  }, [signedIn, showing])

  if (remote && signedIn) return <Start remote={remote} offline={offline} onSettings={onSettings} open={open} onOpen={onOpen} onFolders={onFolders} />
  return (
    <div className="relative h-full overflow-y-auto px-6 pt-14">
      <ToSettings onClick={onSettings} className="absolute right-[11px] top-4 wide:right-[19px] wide:top-6 low:top-2" />
      {remote
        ? <SignIn key={remote.account.state} now={remote.account} />
        : <p role="status" className="flex h-full animate-late items-center justify-center gap-3 text-quiet"><Spinner />NodeDesk is starting…</p>}
    </div>
  )
}

/** The page of somebody who is signed in. Only its middle part scrolls, so who uses this PC is always there to see. */
function Start({ remote, offline, onSettings, open, onOpen, onFolders }: Omit<Props, 'remote' | 'showing'> & { remote: Remote }) {
  const { devices, account } = remote
  const move = useMove(remote, offline)
  const [text, setText] = useState('')
  const [asked, setAsked] = useState<{ id: string } | null>(null)
  useMinutes()

  const many = devices.length >= MANY
  // As soon as files can go there, there is nothing to explain any more.
  const about = devices.find(({ id }) => id === asked?.id)
  const why = about ? grey(about, { ...move.about(about), offline }) : null
  const { problem } = move
  // Who pressed something far down has to see the answer too. Each press counts, also the second one on the same button.
  useLayoutEffect(() => {
    if (asked || problem) document.getElementById('news')?.scrollIntoView?.({ block: 'nearest' })
  }, [asked, problem])
  function close() {
    // Back to the button whose reason this was. That scrolls to it, too.
    if (why && !problem) document.querySelector<HTMLElement>(`[data-device="${CSS.escape(asked?.id ?? '')}"] [data-do="send"]`)?.focus()
    setAsked(null)
    move.dismiss()
  }

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* What gets the focus keeps a little room above and below, for the line around it. */}
      <main className="min-h-0 flex-1 scroll-py-3 overflow-y-auto overflow-x-hidden">
        {/* As wide as the window, also beside a scrollbar. So the edges stay those of the rows below. */}
        <div className="flex min-h-full w-screen flex-col">
          <div className="flex flex-1 animate-page flex-col px-6 pb-6 wide:px-page low:pb-4">
            <header className="flex shrink-0 items-start gap-2 pb-4 pt-4 wide:pb-5 wide:pt-6 low:pb-1.5 low:pt-2">
              <div className="mr-auto min-w-40 shrink-[99]">
                <Title id="devices" className="truncate font-display text-title font-semibold tracking-tight">Your devices</Title>
                {devices.length > 0 && <p className="mt-1 text-soft low:hidden">{WELCOME}</p>}
              </div>
              {many && (
                <input
                  type="search" aria-label={FIND} placeholder={FIND} value={text} spellCheck={false} onChange={event => setText(event.target.value)}
                  className="mr-3 h-10 w-32 min-w-0 cursor-text select-text rounded-key border border-transparent bg-card px-3 text-ink placeholder:text-quiet two:w-36 wide:w-52"
                />
              )}
              {/* Two accounts are the usual reason for a missing device. */}
              {account.email && devices.length > 0 && (
                <p title={account.email} className="hidden h-10 min-w-0 items-center text-note text-quiet two:flex">
                  <span className="sr-only">Signed in as </span><span className="truncate">{account.email}</span>
                </p>
              )}
              <ToSettings onClick={onSettings} className="-mr-[13px] forced-colors:!mr-0" />
            </header>
            <TheOneLine
              remote={remote} offline={offline} problem={problem} why={why} onClose={close}
            />
            {devices.length === 0 ? <Nobody email={account.email} /> : (
              <div className="full:grid full:grid-cols-[minmax(0,1fr)_440px] full:items-start full:gap-6">
                <Devices remote={remote} offline={offline} find={many ? text : ''} move={move} open={open} onOpen={onOpen} onFolders={onFolders} onWhy={id => { move.dismiss(); setAsked({ id }) }} />
                {move.list}
              </div>
            )}
          </div>
        </div>
      </main>
      {move.strip}
      <ThisPc remote={remote} offline={offline} />
      {move.over}
    </div>
  )
}

function ToSettings({ onClick, className }: { onClick: () => void; className: string }) {
  return <Button look="text" onClick={onClick} className={`!px-3 ${className}`}><Gear aria-hidden="true" size={18} />Settings</Button>
}

/** Shows everything again every minute, because the page says how long ago something was. */
function useMinutes() {
  const [, setMinutes] = useState(0)
  useEffect(() => {
    const timer = setInterval(() => setMinutes(minutes => minutes + 1), 60_000)
    return () => clearInterval(timer)
  }, [])
}
