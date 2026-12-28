import { useCallback, useEffect, useState } from 'react'
import { Question } from './components/parts'
import { useChoices } from './lib/choices'
import { files, thisPc, type Remote } from './lib/remote'
import { useShowing } from './lib/showing'
import { quitting } from './lib/words'
import Home from './pages/Home'
import type { Pc } from './pages/home/Devices'
import HelperSettings from './pages/HelperSettings'
import Licences from './pages/Licences'
import RemoteDesktop from './pages/RemoteDesktop'
import Settings from './pages/Settings'
import Viewer from './pages/Viewer'
import Voice from './pages/Voice'

/** Reaching the internet takes a moment after the start. Until then it is not missing. */
const PATIENCE = 6000

type Place = 'home' | 'settings' | 'helper' | 'voice' | 'desktop' | 'licences' | { pc: Pc }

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
  const home = useCallback(() => setPlace('home'), [])
  const settings = () => setPlace('settings')

  // Another PC and the settings of the account are gone with it. The main page says what happened.
  const signedIn = remote?.account.state === 'in'
  useEffect(() => {
    if (!signedIn) setPlace(place => (typeof place === 'object' || place === 'settings' ? 'home' : place))
  }, [signedIn])

  switch (place) {
    case 'home':
      return <Home remote={remote} offline={offline} showing={showing} onSettings={settings} onOpen={pc => setPlace({ pc })} />
    case 'settings':
      return <Settings remote={remote} onBack={home} onOpen={setPlace} />
    case 'helper':
      return <HelperSettings onBack={settings} />
    case 'voice':
      return <Voice onBack={settings} />
    case 'desktop':
      return <RemoteDesktop onBack={settings} />
    case 'licences':
      return <Licences onBack={settings} />
    default:
      return <Viewer pc={place.pc} showing={showing} kept={kept} onLeave={home} />
  }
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
