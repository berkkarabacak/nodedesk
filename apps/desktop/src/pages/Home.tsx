import { Plus, Search, Settings as Gear, X } from 'lucide-react'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import logo from '../assets/lockup.svg'
import { Group } from '../components/Group'
import { Popup, usePopup } from '../components/Menu'
import { Button, Dialog, Icon, Spinner, Status, Title } from '../components/parts'
import { thisPc, type Remote } from '../lib/remote'
import type { Pc } from '../lib/tabs'
import { ADD_PC, APPEARS, COMPUTERS, FIND, grey, initials, second, standing, there } from '../lib/words'
import { Devices } from './home/Devices'
import { useMove } from './home/Move'
import { Nobody } from './home/Nobody'
import { TheOneLine } from './home/Notice'
import { SignIn } from './home/SignIn'
import { LinkStep, Step } from './home/Steps'
import { ThisPc } from './home/ThisPc'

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
  const { devices, account, connected, asking } = remote
  const move = useMove(remote, offline)
  /** What somebody looks for. Null while the field is closed. */
  const [text, setText] = useState<string | null>(null)
  const [asked, setAsked] = useState<{ id: string } | null>(null)
  const [adding, setAdding] = useState(false)
  const glass = useRef<HTMLButtonElement>(null)
  useMinutes()

  const some = devices.length > 0
  const online = devices.filter(one => one.platform === 'windows' && standing(one, { ...move.about(one), connected: connected.includes(one.id), asking, offline })[0] === 'on').length
  // As soon as files can go there, there is nothing to explain any more.
  const about = devices.find(({ id }) => id === asked?.id)
  const why = about ? grey(about, { ...move.about(about), offline }) : null
  const { problem } = move
  // Who pressed something far down has to see the answer too. Each press counts, also the second one on the same button.
  useLayoutEffect(() => {
    if (asked || problem) document.getElementById('news')?.scrollIntoView?.({ block: 'nearest' })
  }, [asked, problem])
  function close() {
    // Back to the device whose reason this was. That scrolls to it, too.
    if (why && !problem) document.querySelector<HTMLElement>(`[data-device="${CSS.escape(asked?.id ?? '')}"] [data-do="more"]`)?.focus()
    setAsked(null)
    move.dismiss()
  }
  function shut() {
    setText(null)
    glass.current?.focus()
  }
  useSlash(some, () => setText(text => text ?? ''))

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* What gets the focus keeps a little room above and below, for the line around it. */}
      <main className="min-h-0 flex-1 scroll-py-3 overflow-y-auto overflow-x-hidden">
        {/* As wide as the window, also beside a scrollbar. So the edges stay those of the rows below. */}
        <div className="flex min-h-full w-screen flex-col">
          <header className="flex h-[clamp(64px,6.5vw,100px)] shrink-0 items-center gap-[clamp(2px,1vw,14px)] border-b border-line px-6 wide:px-page low:h-14">
            <img src={logo} alt="NodeDesk" draggable={false} className="mr-auto h-auto w-[clamp(112px,21.7vw,334px)] min-w-0 low:w-[clamp(112px,21.7vw,180px)]" />
            {some && <Icon ref={glass} icon={Search} label={FIND} aria-expanded={text !== null} onClick={() => (text === null ? setText('') : shut())} className={tool} />}
            <Icon icon={Gear} label="Settings" onClick={onSettings} className={tool} />
            <Me email={account.email} onSettings={onSettings} />
          </header>
          <div className="flex flex-1 animate-page flex-col px-6 pb-6 wide:px-page low:pb-4">
            <div className="flex shrink-0 items-center gap-[clamp(14px,3vw,46px)] py-[clamp(16px,2.6vw,38px)] low:py-3">
              <Title id="devices" className="truncate font-display text-[clamp(24px,3.25vw,50px)] font-semibold leading-tight tracking-tight low:text-[24px]">{COMPUTERS}</Title>
              {some && <p role="status" className={`flex min-w-0 items-center gap-[0.6em] whitespace-nowrap text-[clamp(14px,1.76vw,27px)] low:text-[15px] ${online ? 'text-accent' : 'text-quiet'}`}>
                <span aria-hidden="true" className={`h-[0.65em] w-[0.65em] shrink-0 rounded-full border border-transparent ${online ? 'bg-accent' : 'bg-off'}`} />{there(online, asking)}
              </p>}
              {some && <Icon look="main" icon={Plus} label={ADD_PC} onClick={() => setAdding(true)} className={`ml-auto !rounded-[26%] ${tool}`} />}
            </div>
            <TheOneLine
              remote={remote} offline={offline} problem={problem} why={why} onClose={close}
            />
            {some && text !== null && (
              <div className="relative mb-[var(--gap)] shrink-0">
                <Search aria-hidden="true" size={20} className="pointer-events-none absolute left-4 top-1/2 -translate-y-1/2 text-quiet" />
                <input
                  type="search" aria-label={FIND} placeholder={FIND} value={text} spellCheck={false} autoFocus
                  onChange={event => setText(event.target.value)}
                  onKeyDown={event => { if (event.key === 'Escape') { event.preventDefault(); shut() } }}
                  className="h-12 w-full cursor-text select-text rounded-tile border border-edge bg-card pl-12 pr-14 text-head text-ink placeholder:text-quiet [&::-webkit-search-cancel-button]:hidden"
                />
                <Icon icon={X} label="Close the search" onClick={shut} className="!absolute right-1 top-1" />
              </div>
            )}
            {!some ? <Nobody email={account.email} /> : (
              <div className="grid gap-[clamp(20px,2.7vw,40px)] [&>*]:min-w-0">
                <Devices remote={remote} offline={offline} find={text ?? ''} move={move} open={open} onOpen={onOpen} onFolders={onFolders} onWhy={id => { move.dismiss(); setAsked({ id }) }} />
                {move.list}
              </div>
            )}
          </div>
        </div>
      </main>
      {move.strip}
      <ThisPc remote={remote} offline={offline} />
      {move.over}
      {adding && <Add email={account.email} count={devices.length} onClose={() => setAdding(false)} />}
    </div>
  )
}

const tool = '!h-[var(--act)] !w-[var(--act)] [&>svg]:h-[var(--glyph)] [&>svg]:w-[var(--glyph)]'

/** Whose account this is. Two accounts are the usual reason for a missing device. */
function Me({ email, onSettings }: { email: string | null; onSettings: () => void }) {
  const { popup, opener } = usePopup('dialog')
  if (!email) return null
  return <>
    <span aria-hidden="true" className="mx-1 h-[clamp(24px,2.7vw,42px)] w-px shrink-0 bg-line max-[420px]:hidden" />
    <button
      type="button" aria-label="Your account" title={email} {...opener}
      className="grid h-11 w-11 shrink-0 place-items-center rounded-full border border-white/10 bg-high text-[clamp(14px,1.6vw,24px)] font-semibold transition-colors duration-100 hover:bg-top wide:h-[clamp(44px,3.9vw,60px)] wide:w-[clamp(44px,3.9vw,60px)] low:!h-11 low:!w-11 low:text-[14px]"
    >
      {initials(email)}
    </button>
    {popup && (
      <Popup {...popup} label="Your account" className="w-72">
        <div className="p-3">
          <p className="text-note text-quiet">Signed in as</p>
          <p className="select-text break-words font-semibold">{email}</p>
          <p className="mt-1 text-pretty text-note text-soft">Devices with this account find each other.</p>
        </div>
        <Button look="text" onClick={() => { popup.onClose(); onSettings() }} className="w-full"><Gear aria-hidden="true" size={17} />Settings</Button>
      </Popup>
    )}
  </>
}

/** How another device comes here. There is nothing to type and no code. */
function Add({ email, count, onClose }: { email: string | null; count: number; onClose: () => void }) {
  const [before] = useState(count)
  const [install, [signIn, mine]] = second(email ?? '')
  // It is there. The page shows it, and this has nothing more to say.
  useEffect(() => { if (count > before) onClose() }, [count, before, onClose])
  return (
    <Dialog title={ADD_PC} onClose={onClose}>
      <div className="mt-4">
        <Group list>
          <LinkStep n={1} words={install} look="main" />
          <Step n={2} title={signIn} text={mine && <span className="select-text text-ink">{mine}</span>} />
        </Group>
      </div>
      <div className="mt-4"><Status light="asking">{APPEARS}</Status></div>
      <div className="mt-4 flex justify-end"><Button look="text" onClick={onClose}>Close</Button></div>
    </Dialog>
  )
}

/** The key "/" opens the search, as on many pages, and Ctrl+F too. */
function useSlash(on: boolean, onPress: () => void) {
  const now = useRef(onPress)
  useLayoutEffect(() => { now.current = onPress })
  useEffect(() => {
    if (!on) return
    const onKey = (event: KeyboardEvent) => {
      const find = event.key === '/' ? !event.ctrlKey : event.ctrlKey && event.key.toLowerCase() === 'f'
      if (!find || event.altKey || event.metaKey || event.defaultPrevented || document.querySelector('dialog[open]')) return
      if (event.target instanceof Element && event.target.matches('input, textarea')) return
      event.preventDefault()
      now.current()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [on])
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
