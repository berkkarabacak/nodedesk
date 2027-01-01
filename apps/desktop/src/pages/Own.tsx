import { House, PanelTop } from 'lucide-react'
import { useEffect, useRef, useState, type Dispatch } from 'react'
import { Icon } from '../components/parts'
import { colours, signs } from '../components/TabList'
import { useJumps } from '../components/useJumps'
import { useChoices } from '../lib/choices'
import { useFullScreen } from '../lib/fullscreen'
import { jumps, NEXT } from '../lib/jumps'
import { windows, type Handed } from '../lib/remote'
import { useShowing, useTitle } from '../lib/showing'
import { useRemote } from '../lib/state'
import type { Going, Turn } from '../lib/tabs'
import { ALL_DEVICES, BACK_TO_TABS, goings } from '../lib/words'
import Viewer from './Viewer'

/** A window that shows only one PC. */
export default function Own() {
  const [pc, setPc] = useState<Handed | null>(null)
  useEffect(() => {
    // Without a PC there is nothing to show.
    windows.about().then(about => (about ? setPc(about) : windows.close())).catch(() => {})
  }, [])
  return pc && <One pc={pc} />
}

function One({ pc: { tab, id, name: before, handed } }: { pc: Handed }) {
  const remote = useRemote()
  const kept = useChoices()
  const showing = useShowing()
  const whole = useRef<HTMLDivElement>(null)
  const screen = useFullScreen(whole, true, kept?.keys !== false)
  const [barOpen, setBarOpen] = useState(false)
  const [going, setGoing] = useState<Going>('busy')
  const [out, setOut] = useState<{ pulled: boolean } | null>(null)
  const name = remote?.devices.find(device => device.id === id)?.name ?? before
  useTitle(name)

  // The other PCs of the account are gone with it.
  const gone = remote !== null && remote.account.state !== 'in'
  useEffect(() => { if (gone) void windows.close().catch(() => {}) }, [gone])

  useJumps(jumps(kept, remote?.devices ?? []), (to, again) => {
    const pc = remote?.devices.find(device => device.id === to)
    if (again || to === id) return true
    void (pc ? windows.go(pc) : windows.step(to === NEXT ? 1 : -1)).catch(() => {})
    return true
  })

  const [turn] = useState<Dispatch<Turn>>(() => (what: Turn) => {
    if (what.t === 'going') setGoing(what.going)
    if (what.t === 'out') setOut({ pulled: false })
    if (what.t === 'close') void windows.close().catch(() => {})
  })
  const Sign = signs[going]
  const bar = (
    <div className="mr-auto flex min-w-0 items-center gap-1">
      <Icon data-first icon={House} label={ALL_DEVICES} onClick={() => void windows.home().catch(() => {})} />
      <Icon icon={PanelTop} label={BACK_TO_TABS} onClick={() => turn({ t: 'out', tab, pulled: false })} />
      <p className="flex min-w-0 items-center gap-2 px-2 font-semibold">
        <Sign aria-hidden="true" size={16} data-going={going} className={`shrink-0 ${colours[going]}`} />
        <span className="truncate">{name}</span>
        <span role="status" className="sr-only">{goings[going]}</span>
      </p>
    </div>
  )
  return (
    <div ref={whole} className="relative h-screen overflow-hidden bg-ground">
      <Viewer
        own tab={tab} pc={{ id, name }} front showing={showing} kept={kept} tabs={bar} several={false} screen={screen}
        barOpen={barOpen} onBar={setBarOpen} turn={turn} handed={handed} out={out}
      />
    </div>
  )
}
