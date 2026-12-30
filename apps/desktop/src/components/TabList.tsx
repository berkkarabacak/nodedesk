import { House, LoaderCircle, Monitor, Plus, Unplug, X, type LucideIcon } from 'lucide-react'
import { useEffect, useRef, type Dispatch, type KeyboardEvent, type ReactNode } from 'react'
import { thisPc, type Device } from '../lib/remote'
import type { Going, Tabs, Turn } from '../lib/tabs'
import { ALL_DEVICES, answer, goings, HOME, LOOKING, MORE_PCS, NO_MORE_PCS } from '../lib/words'
import { chosenTab, walk } from './focus'
import { Items, Popup, usePopup, walk as walkMenu } from './Menu'
import { Icon } from './parts'

const signs: Record<Going, LucideIcon> = { busy: LoaderCircle, on: Monitor, over: Unplug }
const colours: Record<Going, string> = { busy: 'text-accent animate-spin', on: '', over: 'text-fail' }

/** The other devices of the account, for the list behind the plus. */
export type Others = { devices: Device[]; connected: string[]; asking: boolean; offline: boolean }

type Props = { tabs: Tabs; turn: Dispatch<Turn>; others: Others }

/**
 * The start page and every PC that is open. The arrows go from one to the next, and Delete closes a PC. Each PC has this
 * list in its own bar, and only that of the one in front can be used.
 */
export function TabList({ tabs: { open, front }, turn, others }: Props) {
  const list = useRef<HTMLDivElement>(null)
  // The one in front is always in sight, also after the controls beside the list have taken some of its room.
  useEffect(() => {
    const show = () => chosenTab(list.current)?.parentElement?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' })
    const observer = new ResizeObserver(show)
    observer.observe(list.current!)
    show()
    return () => observer.disconnect()
  }, [front, open.length])

  function onKey(event: KeyboardEvent) {
    const all = [0, ...open.map(({ tab }) => tab)]
    const here = all.indexOf(front)
    const next = {
      ArrowRight: (here + 1) % all.length, ArrowLeft: (here + all.length - 1) % all.length, Home: 0, End: all.length - 1,
    }[event.key]
    if (event.ctrlKey || event.altKey || (next === undefined && (event.key !== 'Delete' || !front))) return
    event.preventDefault()
    event.stopPropagation()
    if (next !== undefined) return walk(() => turn({ t: 'front', tab: all[next] }))
    const close = () => turn({ t: 'close', tab: front })
    // Without any PC there is no list either.
    if (open.length > 1) walk(close)
    else close()
  }

  return (
    <div className="mr-auto flex min-w-0 items-center gap-1">
      <div
        ref={list} role="tablist" aria-label="Open PCs" onKeyDown={onKey}
        className="flex min-w-0 items-center gap-1 overflow-x-auto overflow-y-hidden [scrollbar-width:none]"
      >
        <Tab chosen={!front} onChoose={() => turn({ t: 'front', tab: 0 })} icon={<House aria-hidden="true" size={18} />} name={HOME} />
        {open.map(({ tab, pc: { name }, going }) => {
          const Sign = signs[going]
          return (
            <Tab
              key={tab} chosen={tab === front} name={name} state={goings[going]} onChoose={() => turn({ t: 'front', tab })}
              onClose={() => turn({ t: 'close', tab })} icon={<Sign aria-hidden="true" size={16} data-going={going} className={colours[going]} />}
            />
          )
        })}
      </div>
      <Add tabs={{ open, front }} turn={turn} others={others} />
    </div>
  )
}

/** Opens one more PC without a way over the start page. It has only those that are there now. */
function Add({ tabs: { open, front }, turn, others: { devices, connected, asking, offline } }: Omit<Props, 'tabs'> & { tabs: Pick<Tabs, 'open' | 'front'> }) {
  const { popup, opener } = usePopup('menu', 'left')
  const looks = !!popup && front > 0
  useEffect(() => {
    // The start page does that by itself.
    if (!looks) return
    void thisPc.looking(true).catch(() => {})
    return () => void thisPc.looking(false).catch(() => {})
  }, [looks])
  const closed = devices.filter(({ id, platform }) => platform === 'windows' && !open.some(({ pc }) => pc.id === id))
  const there = closed.filter(device => connected.includes(device.id) || answer(device, { offline }) === 'yes')
  const unknown = asking && closed.some(device => answer(device, { offline }) === null)
  const note = unknown ? LOOKING : there.length ? '' : NO_MORE_PCS
  return <>
    <Icon icon={Plus} label={MORE_PCS} {...opener} className="!h-9 !w-9 aria-expanded:bg-high aria-expanded:text-ink" />
    {popup && (
      <Popup {...popup} label={MORE_PCS} role="menu" className="w-64" onKeyDown={event => (event.key === 'Tab' ? popup.onClose() : walkMenu(event))}>
        <Items items={there.map(pc => ({ icon: Monitor, label: pc.name, onSelect: () => turn({ t: 'open', pc }) }))} onClose={popup.onClose} />
        <p role="status" className="px-3 py-2 text-note text-soft empty:hidden">{note}</p>
        <div className={there.length || note ? 'mt-1.5 border-t border-top pt-1.5' : ''}>
          <Items items={[{ icon: House, label: ALL_DEVICES, onSelect: () => turn({ t: 'front', tab: 0 }) }]} onClose={popup.onClose} />
        </div>
      </Popup>
    )}
  </>
}

type TabProps = {
  chosen: boolean
  icon: ReactNode
  name: string
  /** What else is to say about it. */
  state?: string
  onChoose: () => void
  onClose?: () => void
}

/** A PC, or the start page, which has no cross and only a symbol. */
function Tab({ chosen, icon, name, state, onChoose, onClose }: TabProps) {
  const said = state ? `${name}, ${state}` : name
  return (
    <div
      role="presentation" onAuxClick={event => event.button === 1 && onClose?.()}
      className={`flex h-9 items-center rounded-key border border-transparent transition-colors duration-100 ${onClose ? 'w-52 min-w-24 shrink' : 'shrink-0'} ${chosen ? 'bg-high text-ink' : 'text-soft hover:bg-card hover:text-ink'}`}
    >
      <button
        type="button" role="tab" aria-selected={chosen} aria-label={said} title={said} tabIndex={chosen ? 0 : -1} onClick={onChoose}
        className={`flex h-full min-w-0 flex-1 items-center gap-2 rounded-key px-2.5 font-semibold focus-visible:-outline-offset-2 [&>svg]:shrink-0 ${onClose ? '!pr-1' : ''}`}
      >
        {icon}{onClose && <span className="truncate">{name}</span>}
      </button>
      {onClose && (
        <button
          type="button" aria-label={`Close ${name}`} title={`Close ${name}`} tabIndex={-1} onClick={onClose}
          className="mr-1 grid h-7 w-7 shrink-0 place-items-center rounded-md text-quiet hover:bg-top hover:text-ink"
        >
          <X aria-hidden="true" size={15} />
        </button>
      )}
    </div>
  )
}
