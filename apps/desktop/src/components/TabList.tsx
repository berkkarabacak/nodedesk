import { LayoutGrid, LoaderCircle, Monitor, Unplug, X, type LucideIcon } from 'lucide-react'
import { useEffect, useRef, type Dispatch, type KeyboardEvent, type ReactNode } from 'react'
import type { Going, Tabs, Turn } from '../lib/tabs'
import { DEVICES, goings } from '../lib/words'
import { chosenTab, walk } from './focus'

const signs: Record<Going, LucideIcon> = { busy: LoaderCircle, on: Monitor, over: Unplug }
const colours: Record<Going, string> = { busy: 'text-accent animate-spin', on: '', over: 'text-fail' }

type Props = { tabs: Tabs; turn: Dispatch<Turn> }

/**
 * The start page and every PC that is open. The arrows go from one to the next, and Delete closes a PC. Each PC has this
 * list in its own bar, and only that of the one in front can be used.
 */
export function TabList({ tabs: { open, front }, turn }: Props) {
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
    <div
      ref={list} role="tablist" aria-label="Open PCs" onKeyDown={onKey}
      className="mr-auto flex min-w-0 items-center gap-1 overflow-x-auto overflow-y-hidden [scrollbar-width:none]"
    >
      <Tab chosen={!front} onChoose={() => turn({ t: 'front', tab: 0 })} icon={<LayoutGrid aria-hidden="true" size={16} />} name={DEVICES} short />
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
  )
}

type TabProps = {
  chosen: boolean
  icon: ReactNode
  name: string
  /** What else is to say about it. */
  state?: string
  /** In a narrow window only its symbol has room. */
  short?: boolean
  onChoose: () => void
  onClose?: () => void
}

function Tab({ chosen, icon, name, state, short, onChoose, onClose }: TabProps) {
  const said = state ? `${name}, ${state}` : name
  return (
    <div
      role="presentation" onAuxClick={event => event.button === 1 && onClose?.()}
      className={`flex h-9 items-center rounded-key border border-transparent transition-colors duration-100 ${short ? 'shrink-0' : 'w-52 min-w-24 shrink'} ${chosen ? 'bg-high text-ink' : 'text-soft hover:bg-card hover:text-ink'}`}
    >
      <button
        type="button" role="tab" aria-selected={chosen} aria-label={said} title={said} tabIndex={chosen ? 0 : -1} onClick={onChoose}
        className={`flex h-full min-w-0 flex-1 items-center gap-2 rounded-key px-2.5 font-semibold focus-visible:-outline-offset-2 [&>svg]:shrink-0 ${onClose ? '!pr-1' : ''}`}
      >
        {icon}<span className={`truncate ${short ? 'hidden mid:inline' : ''}`}>{name}</span>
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
