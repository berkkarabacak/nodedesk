import { Minimize } from 'lucide-react'
import { useCallback, useEffect, useReducer, useRef, useState, type ReactNode } from 'react'
import { chosenTab, inTabs } from './components/focus'
import { Button, Question } from './components/parts'
import { TabList } from './components/TabList'
import { useChoices } from './lib/choices'
import { useFullScreen, type FullScreen } from './lib/fullscreen'
import { files, inFront, thisPc, type Remote } from './lib/remote'
import { useShowing, useTitle } from './lib/showing'
import { nothing, turn as next, type Pc } from './lib/tabs'
import { EXIT, quitting } from './lib/words'
import Folders from './pages/Folders'
import Home from './pages/Home'
import HelperSettings from './pages/HelperSettings'
import Licences from './pages/Licences'
import RemoteDesktop from './pages/RemoteDesktop'
import Settings from './pages/Settings'
import Viewer from './pages/Viewer'
import Visits from './pages/Visits'
import Voice from './pages/Voice'
import { stands } from './pages/viewer/Bar'

/** Reaching the internet takes a moment after the start. Until then it is not missing. */
const PATIENCE = 6000

type Place = 'home' | 'settings' | 'helper' | 'voice' | 'desktop' | 'visits' | 'licences' | 'folders'

export default function App() {
  return <><Pages /><Quit /></>
}

function Pages() {
  const remote = useRemote()
  const offline = useLasting(remote?.online === false, PATIENCE)
  const showing = useShowing()
  // Asked for on the start page already, so that connecting to a PC never waits for it.
  const kept = useChoices()
  const [place, setPlace] = useState<Place>('home')
  /** The PC whose folders stand beside those of this one. */
  const [other, setOther] = useState<Pc | null>(null)
  const home = useCallback(() => setPlace('home'), [])
  const settings = () => setPlace('settings')

  const [tabs, turn] = useReducer(next, nothing)
  const { open, front } = tabs
  const some = open.length > 0
  const whole = useRef<HTMLDivElement>(null)
  const screen = useFullScreen(whole, some, front > 0 && kept?.keys !== false)
  const [barOpen, setBarOpen] = useState(false)

  // The other PCs and the settings of the account are gone with it. The main page says what happened.
  const signedIn = remote?.account.state === 'in'
  useEffect(() => {
    if (signedIn) return
    turn({ t: 'none' })
    setPlace(place => (place === 'settings' || place === 'folders' ? 'home' : place))
  }, [signedIn])

  // A PC that was removed has no folders to see.
  const gone = place === 'folders' && !remote?.devices.some(({ id }) => id === other?.id)
  useEffect(() => { if (gone) setPlace('home') }, [gone])

  /** As it is called now. */
  const name = (id: string, before: string) => remote?.devices.find(device => device.id === id)?.name ?? before
  const named = { ...tabs, open: open.map(one => ({ ...one, pc: { ...one.pc, name: name(one.pc.id, one.pc.name) } })) }
  useTitle(named.open.find(({ tab }) => tab === front)?.pc.name)
  useEffect(() => void inFront(front).catch(() => {}), [front])
  useEffect(() => {
    if (!some) return
    const shortcut = (event: KeyboardEvent) => {
      const by = event.key === 'PageDown' ? 1 : event.key === 'PageUp' ? -1 : 0
      if (!by || !event.ctrlKey || !event.altKey || document.querySelector('dialog[open]')) return
      event.preventDefault()
      event.stopPropagation()
      if (!event.repeat) turn({ t: 'step', by })
    }
    window.addEventListener('keydown', shortcut, true)
    return () => window.removeEventListener('keydown', shortcut, true)
  }, [some])

  const pages: Record<Place, () => ReactNode> = {
    home: () => (
      <Home
        remote={remote} offline={offline} showing={showing} onSettings={settings}
        open={open.map(({ pc }) => pc.id)} onOpen={pc => turn({ t: 'open', pc })}
        onFolders={pc => { setOther(pc); setPlace('folders') }}
      />
    ),
    settings: () => <Settings remote={remote} onBack={home} onOpen={setPlace} />,
    helper: () => <HelperSettings onBack={settings} />,
    voice: () => <Voice onBack={settings} />,
    desktop: () => <RemoteDesktop onBack={settings} />,
    visits: () => <Visits onBack={settings} />,
    licences: () => <Licences onBack={settings} />,
    folders: () => remote && other && <Folders pc={{ ...other, name: name(other.id, other.name) }} name={remote.name} access={remote.access} onBack={home} />,
  }
  const others = { devices: remote?.devices ?? [], connected: remote?.connected ?? [], asking: remote?.asking ?? false, offline }
  const list = <TabList tabs={named} turn={turn} others={others} />
  return (
    <div ref={whole} className="relative h-screen overflow-hidden bg-ground">
      {!front && (
        <div className="flex h-full flex-col">
          {some && <Above screen={screen}>{list}</Above>}
          <div className="min-h-0 flex-1">{pages[place]()}</div>
        </div>
      )}
      {named.open.map(({ tab, pc }) => (
        <Viewer
          key={tab} tab={tab} pc={pc} front={tab === front} showing={showing} kept={kept} tabs={list} several={open.length === 2}
          screen={screen} barOpen={barOpen} onBar={setBarOpen} turn={turn}
        />
      ))}
    </div>
  )
}

/** The tabs above the pages that show no PC. */
function Above({ screen: { full, toggle }, children }: { screen: FullScreen; children: ReactNode }) {
  const bar = useRef<HTMLElement>(null)
  useEffect(() => { if (inTabs()) chosenTab(bar.current)?.focus() }, [])
  return (
    <nav ref={bar} aria-label="Tabs" className={`flex shrink-0 items-center gap-1 ${stands}`}>
      {children}
      {full && <Button look="text" onClick={toggle} className="!px-3"><Minimize aria-hidden="true" size={17} />{EXIT}</Button>}
    </nav>
  )
}

/** Asks on every page before NodeDesk ends while files are on their way. */
function Quit() {
  const [asked, setAsked] = useState(false)
  useEffect(() => {
    const listening = files.onQuit(() => setAsked(true))
    return () => void listening.then(stop => stop(), () => {})
  }, [])
  const [title, text] = quitting
  return asked && <Question title={title} text={text} no="Keep running" yes="Quit" doing="Quitting…" action={files.quit} onClose={() => setAsked(false)} />
}

/** The state of this PC. Null until it is known. */
function useRemote(): Remote | null {
  const [remote, setRemote] = useState<Remote | null>(null)
  useEffect(() => {
    let here = true
    const tell = (next: Remote) => here && setRemote(next)
    const listening = thisPc.onChange(tell)
    void listening.then(thisPc.status).then(tell, () => {})
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [])
  return remote
}

/** True as soon as something has been so for a while. */
function useLasting(so: boolean, milliseconds: number): boolean {
  const [lasting, setLasting] = useState(false)
  useEffect(() => {
    setLasting(false)
    if (!so) return
    const timer = setTimeout(setLasting, milliseconds, true)
    return () => clearTimeout(timer)
  }, [so, milliseconds])
  return so && lasting
}
