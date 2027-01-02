import { ArrowUpRight, ChevronRight, Ellipsis, FileUp, Folder, Monitor, Pencil, Smartphone, Trash2 } from 'lucide-react'
import { useEffect, useId, useState, type KeyboardEvent } from 'react'
import { useAttempt } from '../../components/attempt'
import { Button, Dialog, field, Icon, Question, Status } from '../../components/parts'
import { useMenu } from '../../components/Menu'
import { devices as native, type Device, type Remote } from '../../lib/remote'
import type { Pc } from '../../lib/tabs'
import { grey, HERE, others, removing, sending, sides, standing, type Around, type Light } from '../../lib/words'
import type { Held, Move } from './Move'
import { view } from './views'

/** How long a device that was just added stands out. */
const NEW = 8000
/** The account keeps this many letters, or fewer of those that need more room. */
const LONGEST = 64
/** Whether the row with the others was opened or closed. It counts until NodeDesk ends. */
const OPENED = 'others'

type Props = {
  remote: Remote
  offline: boolean
  /** Only devices with this in their names. */
  find: string
  move: Move
  /** The ids of the PCs that have a tab. */
  open: string[]
  onOpen: (pc: Pc) => void
  /** Somebody wants to see the folders of this PC. */
  onFolders: (pc: Pc) => void
  /** Somebody wants to know why files cannot go to the device with this id. */
  onWhy: (id: string) => void
}

/** A PC that is there has a card. While nobody knows yet, one that was there last keeps its card. */
function hasCard(device: Device, around: Around): boolean {
  const [light] = standing(device, around)
  return device.platform === 'windows' && (light === 'on' || (light === 'asking' && device.last?.here === 'yes'))
}

/** The other devices of the account: cards for the PCs that are there, and one row that opens for all others. */
export function Devices({ remote: { devices, connected, asking }, offline, find, move, open, onOpen, onFolders, onWhy }: Props) {
  const { rows, added } = useRows(devices)
  const [question, setQuestion] = useState<{ id: string; remove: boolean } | null>(null)
  const device = devices.find(({ id }) => id === question?.id)
  const close = () => setQuestion(null)
  const wanted = find.trim().toLocaleLowerCase()
  const shown = rows.filter(({ name }) => name.toLocaleLowerCase().includes(wanted)).map(one => {
    const { held, ...files } = move.about(one)
    const around: Around = { ...files, connected: connected.includes(one.id), added: added.includes(one), asking, offline }
    return {
      device: one, held, around, open: open.includes(one.id),
      onOpen: () => onOpen(one), onFolders: () => onFolders(one), onSend: () => move.send(one), onWhy: () => onWhy(one.id),
      onRename: () => setQuestion({ id: one.id, remove: false }), onRemove: () => setQuestion({ id: one.id, remove: true }),
    }
  })
  const cards = shown.filter(({ device, around }) => hasCard(device, around))
  const rest = shown.filter(one => !cards.includes(one))

  // Whoever had the focus on a device that is gone now goes on at the top of the page.
  useEffect(() => {
    if (document.activeElement === document.body) document.getElementById('devices')?.focus({ preventScroll: true })
  }, [devices.length])
  useEffect(() => {
    if (!device) setQuestion(null)
  }, [device])

  return (
    <section aria-labelledby="devices" className="min-w-0" onKeyDown={walk}>
      <p role="status" className="sr-only">{added.map(one => `${one.name} was added to your devices.`).join(' ')}</p>
      {cards.length > 0 && (
        <ul className={`m-0 grid list-none grid-cols-1 gap-[var(--gap)] p-0 two:grid-cols-2 ${cards.length > 4 ? 'wide:grid-cols-3' : ''}`}>
          {cards.map(one => <Card key={one.device.id} {...one} view={view(devices, one.device.id)} />)}
        </ul>
      )}
      {rest.length > 0 && (
        // Nobody finds something behind a closed row: a search, files that are held over the window, and what was just added open it.
        <Others key={wanted ? 'found' : 'all'} rows={rest} alone={!cards.length} found={!!wanted} must={rest.some(({ held, around }) => around.added || held === 'over' || held === 'can')} />
      )}
      {!shown.length && <p role="status" className="break-words text-quiet">No device has “{find.trim()}” in its name.</p>}
      {device && (question?.remove
        ? <Remove key={device.id} device={device} onClose={close} />
        : <Rename key={device.id} device={device} onClose={close} />)}
    </section>
  )
}

/** In a contrast theme every card has an edge, so this one gets the colour of Windows for what is chosen. */
const CHOSEN = 'forced-colors:!outline-4 forced-colors:!outline-[Highlight]'
const edge = (held: Held | undefined, added = false) =>
  (held === 'over' ? `outline-accent ${CHOSEN}` : held === 'can' ? 'outline-dashed outline-accent/70' : added && !held ? `outline-accent ${CHOSEN}` : 'outline-transparent')

type OneProps = {
  device: Device
  around: Around
  held?: Held
  /** It has a tab already. */
  open: boolean
  onOpen: () => void
  onFolders: () => void
  onSend: () => void
  onWhy: () => void
  onRename: () => void
  onRemove: () => void
}

/** What a card and a row have in common: the menu behind "...", also for a right-click. */
function useMore({ device, around, onFolders, onSend, onWhy, onRename, onRemove }: OneProps) {
  const { name, platform } = device
  const why = grey(device, around) ?? undefined
  return {
    why,
    ...useMenu(`More for ${name}`, [
      { icon: FileUp, label: 'Send files', off: why, onSelect: why ? onWhy : onSend },
      ...(platform === 'windows' ? [{ icon: Folder, label: 'Show folders', off: why, onSelect: why ? onWhy : onFolders }] : []),
      { icon: Pencil, label: 'Rename', onSelect: onRename }, { icon: Trash2, label: 'Remove', bad: true, onSelect: onRemove },
    ]),
  }
}

/** The picture of a device with its dot. */
function Sign({ device, light }: { device: Device; light?: Light }) {
  const Symbol = device.platform === 'windows' ? Monitor : Smartphone
  const dot = { on: 'bg-accent', warn: 'bg-warn', ring: '', asking: 'animate-breathe bg-quiet' }
  return (
    <span aria-hidden="true" className="relative grid h-[var(--sign)] w-[var(--sign)] shrink-0 place-items-center">
      <Symbol strokeWidth={1.7} className="h-full w-full" />
      {light && light !== 'ring' && <span data-light={light} className={`absolute bottom-[4%] right-[-4%] h-[30%] w-[30%] rounded-full border border-transparent shadow-[0_0_0_3px_theme(colors.card)] ${dot[light]}`} />}
    </span>
  )
}

const act = '!h-[var(--act)] !w-[var(--act)] !rounded-[26%] [&>svg]:h-[var(--glyph)] [&>svg]:w-[var(--glyph)]'

function Card(props: OneProps & { view: { src: string; filter?: string } }) {
  const { device, around, held, open, view, onOpen, onFolders, onWhy } = props
  const { id, name } = device
  const [light, words] = standing(device, around)
  const { why, menu, opener, onContextMenu } = useMore(props)
  const go = open ? 'Show' : 'Connect to'
  return (
    <li
      data-device={id} onContextMenu={onContextMenu}
      className={`group relative flex min-w-0 flex-col overflow-hidden rounded-[var(--round)] border border-white/10 bg-card outline outline-2 -outline-offset-2 transition-colors duration-100 has-[[data-do=connect]:hover]:border-accent/50 ${edge(held, around.added)}`}
    >
      <div className="relative overflow-hidden">
        <img
          src={view.src} alt="" draggable={false} style={{ filter: view.filter }}
          className={`block aspect-[708/395] w-full object-cover transition-transform duration-500 low:aspect-[5/2] group-has-[[data-do=connect]:hover]:scale-[1.02] ${held === 'cannot' ? 'opacity-40' : ''}`}
        />
        {held && (
          <p className={`absolute inset-0 z-10 grid place-items-center p-4 text-center font-semibold ${held === 'over' ? 'bg-accent text-accent-ink forced-colors:bg-[Highlight] forced-colors:text-[HighlightText] forced-colors:forced-color-adjust-none' : 'bg-ground/75 text-ink'}`}>
            <span className="flex min-w-0 max-w-full items-center gap-2">
              {held !== 'cannot' && <FileUp aria-hidden="true" size={20} className="shrink-0" />}
              <span className="line-clamp-2 break-words">{held === 'over' ? HERE : held === 'can' ? sending(name)[0] : why}</span>
            </span>
          </p>
        )}
      </div>
      <div className="flex h-[var(--bar)] items-center gap-[clamp(4px,1vw,16px)] pl-[calc(var(--side)+4px)] pr-[var(--side)]">
        <Sign device={device} light={light} />
        <div className="ml-[clamp(6px,1vw,16px)] min-w-0 flex-1">
          <p title={name} className="truncate text-[length:var(--called)] font-semibold leading-tight tracking-tight">{name}</p>
          <p className={words === 'Online' ? 'sr-only' : 'truncate text-note text-quiet'} title={words}>{words}</p>
        </div>
        {/* The whole card belongs to this button. What lies above it has a button of its own. */}
        <Icon icon={Folder} label={sides.button(name)} off={why} onOff={onWhy} data-do="folders" onClick={onFolders} className={`z-10 border-0 ${act}`} />
        <Button
          look="main" aria-label={`${go} ${name}`} title={`${go} ${name}`} data-do="connect" onClick={onOpen}
          className={`!px-0 ${act} after:absolute after:inset-0 after:rounded-[var(--round)] focus-visible:outline-none focus-visible:after:-outline-offset-4 focus-visible:after:outline focus-visible:after:outline-[3px] focus-visible:after:outline-accent-soft`}
        >
          <ArrowUpRight aria-hidden="true" />
        </Button>
      </div>
      <Icon
        icon={Ellipsis} label={`More for ${name}`} data-do="more" {...opener}
        className={`absolute right-[clamp(10px,1.43vw,20px)] top-[clamp(10px,1.43vw,20px)] z-10 !h-11 !w-11 !rounded-full !bg-ground/65 !text-ink hover:!bg-high wide:!h-[clamp(44px,3.9vw,60px)] wide:!w-[clamp(44px,3.9vw,60px)] low:!h-11 low:!w-11 [&>svg]:h-[60%] [&>svg]:w-[60%] ${held ? 'invisible' : ''}`}
      />
      {menu}
    </li>
  )
}

const remembered = () => { try { return sessionStorage.getItem(OPENED) } catch { return null } }

/** `alone`: no PC is there, so this is all there is to see. `found`: these fit the search. `must`: somebody has to see one of them now. */
function Others({ rows, alone, found, must }: { rows: OneProps[]; alone: boolean; found: boolean; must: boolean }) {
  const [chosen, setChosen] = useState(() => (found ? null : remembered()))
  const list = useId()
  const open = must || (chosen ? chosen === 'yes' : alone || found)
  function turn() {
    const next = open ? 'no' : 'yes'
    setChosen(next)
    if (found) return
    try { sessionStorage.setItem(OPENED, next) } catch { /* Then it counts as long as this page is there. */ }
  }
  return (
    <div className={`overflow-hidden rounded-[clamp(18px,2vw,31px)] border border-white/10 bg-card ${alone ? '' : 'mt-[clamp(20px,2.7vw,40px)] low:mt-4'}`}>
      <button
        type="button" aria-expanded={open} aria-controls={list} onClick={turn}
        className="flex h-[clamp(60px,6.25vw,96px)] w-full items-center gap-[clamp(12px,1.8vw,28px)] rounded-[inherit] border border-transparent px-[clamp(16px,2.35vw,36px)] text-left text-[clamp(16px,2vw,30px)] font-semibold tracking-tight transition-colors duration-100 hover:bg-high focus-visible:-outline-offset-4 low:h-14 low:text-[16px]"
      >
        <ChevronRight aria-hidden="true" className={`h-[1.1em] w-[1.1em] shrink-0 transition-transform duration-200 ${open ? 'rotate-90' : ''}`} />
        <Monitors />
        <span className="truncate leading-tight">{others(rows.map(({ device }) => device))}</span>
        <span className="rounded-full bg-high px-[0.65em] text-[0.8em] leading-[1.6] text-ink">{rows.length}</span>
      </button>
      <ul id={list} hidden={!open} className="m-0 list-none p-0">{open && rows.map(one => <Other key={one.device.id} {...one} />)}</ul>
    </div>
  )
}

function Monitors() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" className="h-[1.5em] w-[1.5em] shrink-0">
      <rect x="2" y="3.5" width="14" height="10" rx="1.5" />
      <path d="M9 13.5V17m-2.75 0H19.5a1.5 1.5 0 0 0 1.5-1.5V9a1.5 1.5 0 0 0-1.5-1.5H19M15 17v3.5m-3 0h6" />
    </svg>
  )
}

/** A device that has no card. A PC that sleeps can be connected to all the same: that wakes it. */
function Other(props: OneProps) {
  const { device, around, held, open, onOpen, onSend } = props
  const { id, name, platform } = device
  const [light, words] = standing(device, around)
  const { why, menu, opener, onContextMenu } = useMore(props)
  const go = open ? 'Show' : 'Connect to'
  const Symbol = platform === 'windows' ? Monitor : Smartphone
  return (
    <li
      data-device={id} onContextMenu={onContextMenu}
      className={`flex min-h-[72px] items-center gap-[clamp(8px,1.2vw,18px)] border-t border-white/10 py-2.5 pl-[clamp(16px,2.35vw,36px)] pr-[var(--side)] outline outline-2 -outline-offset-2 low:min-h-16 low:py-1.5 ${held === 'over' ? 'bg-accent-deep' : ''} ${edge(held, around.added)}`}
    >
      <Symbol aria-hidden="true" size={26} strokeWidth={1.7} className="shrink-0 text-soft" />
      <div className="min-w-0 flex-1">
        <p title={name} className="truncate text-name font-semibold">{name}</p>
        {held
          ? <p className={`line-clamp-2 text-note ${held === 'cannot' ? 'text-quiet' : 'font-semibold text-accent'}`}>{held === 'over' ? HERE : held === 'can' ? sending(name)[0] : why}</p>
          : <Status light={light}>{words}</Status>}
      </div>
      {!held && <>
        {platform === 'windows'
          ? <Icon look="plain" icon={ArrowUpRight} label={`${go} ${name}`} data-do="connect" onClick={onOpen} className="!h-11 !w-11" />
          : <Icon look="plain" icon={FileUp} label={`Send files to ${name}`} data-do="send" onClick={onSend} className="!h-11 !w-11" />}
        <Icon icon={Ellipsis} label={`More for ${name}`} data-do="more" {...opener} className="!h-11 !w-11" />
      </>}
      {menu}
    </li>
  )
}

/** The arrows go from device to device, and stay on the same button if the next one has it. */
function walk(event: KeyboardEvent<HTMLElement>) {
  if (event.ctrlKey || event.altKey || event.shiftKey || event.metaKey || !(event.target instanceof HTMLElement)) return
  const cards = [...event.currentTarget.querySelectorAll('[data-device]')]
  const here = cards.findIndex(card => card.contains(event.target as Node))
  if (here < 0) return
  const next = event.key === 'ArrowLeft' ? cards[here - 1] : event.key === 'ArrowRight' ? cards[here + 1]
    : event.key === 'ArrowUp' ? beside(cards, here, -1) : event.key === 'ArrowDown' ? beside(cards, here, 1) : undefined
  const same = next?.querySelector<HTMLElement>(`[data-do="${event.target.dataset.do}"]`)
  const button = same ?? next?.querySelector<HTMLElement>('[data-do="connect"], [data-do="send"]')
  if (!button) return
  event.preventDefault()
  button.focus()
}

/** The nearest card in the next row below (1) or above (-1). */
function beside(cards: Element[], here: number, way: 1 | -1): Element | undefined {
  const places = cards.map(card => card.getBoundingClientRect())
  const { left, top } = places[here]
  const far = (n: number) => (places[n].top - top) * way * 10_000 + Math.abs(places[n].left - left)
  const [nearest] = places.map((_, n) => n).filter(n => (places[n].top - top) * way > 1).sort((a, b) => far(a) - far(b))
  return cards[nearest]
}

// Whoever cancels does not want it any more. If Google has heard of it already, the list shows that.
const stop = () => void native.cancel().catch(() => {})

function Remove({ device: { id, name }, onClose }: { device: Device; onClose: () => void }) {
  const [title, words] = removing(name)
  return <Question title={title} text={words} no="Keep" yes="Remove" doing="Removing…" action={() => native.remove(id)} stop={stop} onClose={onClose} />
}

function Rename({ device: { id, name }, onClose }: { device: Device; onClose: () => void }) {
  const { problem, busy, attempt } = useAttempt()
  const [text, setText] = useState(name)
  // What it is called now, also when the new name arrives a moment before the end.
  const [title] = useState(`Rename ${name}`)

  function close() {
    if (busy) stop()
    onClose()
  }
  async function save() {
    if (text.trim() === name || await attempt(() => native.rename(id, text.trim()))) onClose()
  }
  return (
    <Dialog title={title} onClose={close}>
      <form onSubmit={event => { event.preventDefault(); if (!busy) void save() }}>
        <input
          value={text} maxLength={LONGEST} readOnly={busy} spellCheck={false} aria-label="Name on all your devices" aria-describedby="name-hint"
          onFocus={event => event.target.select()} onChange={event => setText(event.target.value)} className={`${field} mt-4`}
        />
        <p id="name-hint" role={problem ? 'alert' : undefined} className={`mt-2 text-note ${problem ? 'text-fail' : 'text-soft'}`}>
          {problem || 'All your devices see this name. Leave it empty for its own name.'}
        </p>
        <div className="mt-6 flex flex-wrap justify-end gap-2">
          <Button look="text" onClick={close}>Cancel</Button>
          <Button look="main" type="submit" busy={busy}>{busy ? 'Saving…' : 'Save'}</Button>
        </div>
      </form>
    </Dialog>
  )
}

/**
 * The rows keep their places while somebody looks at them, also when a device
 * is used meanwhile. What comes later goes to the end and stands out for a while.
 */
function useRows(devices: Device[]) {
  const ids = devices.map(device => device.id)
  const [places, setPlaces] = useState(ids)
  const [added, setAdded] = useState<string[]>([])
  const left = places.filter(id => ids.includes(id))
  const fresh = ids.filter(id => !places.includes(id))
  if (fresh.length || left.length < places.length) setPlaces([...left, ...fresh])
  if (fresh.length) setAdded(fresh)

  useEffect(() => {
    if (!added.length) return
    const timer = setTimeout(setAdded, NEW, [])
    return () => clearTimeout(timer)
  }, [added])
  return {
    rows: [...devices].sort((a, b) => places.indexOf(a.id) - places.indexOf(b.id)),
    added: devices.filter(device => added.includes(device.id)),
  }
}
