import { Minimize } from 'lucide-react'
import { useCallback, useEffect, useLayoutEffect, useReducer, useRef, useState, type Dispatch, type ReactNode } from 'react'
import { chosenTab, inTabs } from './components/focus'
import { Button, Question } from './components/parts'
import { TabList } from './components/TabList'
import { useJumps } from './components/useJumps'
import { useChoices } from './lib/choices'
import { useFullScreen, type FullScreen } from './lib/fullscreen'
import { files, inFront, windows } from './lib/remote'
import { useShowing, useTitle } from './lib/showing'
import { jumps, NEXT, PREVIOUS } from './lib/jumps'
import { useRemote } from './lib/state'
import { begin, turn as next, type Pc, type Turn } from './lib/tabs'
import { EXIT, quitting } from './lib/words'
import Folders from './pages/Folders'
import Home from './pages/Home'
import HelperSettings from './pages/HelperSettings'
import Licences from './pages/Licences'
import Own from './pages/Own'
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
  const [own] = useState(windows.own)
  if (own) return <Own />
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

  const [tabs, change] = useReducer(next, Date.now(), begin)
  const { open, front } = tabs
  const some = open.length > 0
  const whole = useRef<HTMLDivElement>(null)
  const screen = useFullScreen(whole, some, front > 0 && kept?.keys !== false)
  const [barOpen, setBarOpen] = useState(false)

  const wanted = useRef<(pc: Pc) => boolean>(() => false)
  /** The same as `change`, but a PC opens where the person wants it, or where it is already. */
  const turn = useCallback((what: Turn) => {
    if (what.t !== 'open' || !wanted.current(what.pc)) return change(what)
    windows.open(what.pc).catch(() => change(what))
  }, [])
  const apart = useApart(turn)
  useLayoutEffect(() => {
    wanted.current = pc => apart.includes(pc.id) || (kept?.windows === true && !open.some(one => one.pc.id === pc.id))
  })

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
  const beside = apart.length > 0
  useJumps(jumps(kept, remote?.devices ?? []), (to, again) => {
    const by = to === NEXT ? 1 : to === PREVIOUS ? -1 : 0
    const pc = remote?.devices.find(({ id }) => id === to)
    if (by ? !some && !beside : !pc) return false
    if (again) return true
    // Behind the last tab come the other windows, and then again this one.
    const all = [0, ...open.map(({ tab }) => tab)]
    if (pc) turn({ t: 'open', pc })
    else if (beside && front === all.at(by === 1 ? -1 : 0)) void windows.step(by as 1 | -1).catch(() => {})
    else change({ t: 'step', by: by as 1 | -1 })
    return true
  })
  useEffect(() => {
    const listening = windows.onStep(by => change({ t: 'front', tab: by === 1 ? 0 : tabs.open.at(-1)?.tab ?? 0 }))
    return () => void listening.then(stop => stop(), () => {})
  }, [tabs.open])

  const pages: Record<Place, () => ReactNode> = {
    home: () => (
      <Home
        remote={remote} offline={offline} showing={showing} onSettings={settings}
        open={[...open.map(({ pc }) => pc.id), ...apart]} onOpen={pc => turn({ t: 'open', pc })}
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
      {named.open.map(({ tab, pc, handed = false, out = null }) => (
        <Viewer
          key={tab} tab={tab} pc={pc} front={tab === front} showing={showing} kept={kept} tabs={list} several={open.length === 2}
          screen={screen} barOpen={barOpen} onBar={setBarOpen} turn={turn} handed={handed} out={out}
        />
      ))}
    </div>
  )
}

/** The ids of the PCs that have a window of their own. Those that come back from there become tabs. */
function useApart(turn: Dispatch<Turn>): string[] {
  const [apart, setApart] = useState<string[]>([])
  useEffect(() => {
    let here = true
    const take = async () => {
      for (const { tab, id, name, handed } of await windows.back()) {
        const pc = { id, name }
        turn(tab ? { t: 'back', tab, handed, pc } : { t: 'open', pc })
      }
    }
    const listening = [windows.onApart(ids => here && setApart(ids)), windows.onBack(() => void take().catch(() => {}))]
    void Promise.all(listening).then(async () => {
      const ids = await windows.apart()
      if (here) setApart(ids)
      await take()
    }).catch(() => {})
    return () => {
      here = false
      for (const one of listening) void one.then(stop => stop(), () => {})
    }
  }, [turn])
  return apart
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
