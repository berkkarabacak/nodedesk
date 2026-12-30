import { Ellipsis, FileUp, FolderOpen, Monitor, Pencil, Smartphone, Trash2 } from 'lucide-react'
import { useEffect, useState, type KeyboardEvent } from 'react'
import { useAttempt } from '../../components/attempt'
import { Button, Dialog, field, Icon, Question, Status, Tile } from '../../components/parts'
import { useMenu } from '../../components/Menu'
import { devices as others, type Device, type Remote } from '../../lib/remote'
import type { Pc } from '../../lib/tabs'
import { answer, grey, HERE, removing, sending, sides, standing, type Around } from '../../lib/words'
import type { Held, Move } from './Move'

/** How long a device that was just added stands out. */
const NEW = 8000
/** The account keeps this many letters, or fewer of those that need more room. */
const LONGEST = 64

/** So many stand beside each other that none is left alone in a row, if that is possible. */
const columns = (count: number) =>
  count === 1 ? 'two:max-w-[520px]' : count === 2 || count === 4 ? 'two:grid-cols-2' : 'two:grid-cols-2 wide:grid-cols-3 huge:grid-cols-4'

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

/** The other devices of the account. */
export function Devices({ remote: { devices, connected, asking }, offline, find, move, open, onOpen, onFolders, onWhy }: Props) {
  const { rows, added } = useRows(devices)
  const [question, setQuestion] = useState<{ id: string; remove: boolean } | null>(null)
  const device = devices.find(({ id }) => id === question?.id)
  const close = () => setQuestion(null)
  const wanted = find.trim().toLocaleLowerCase()
  const shown = rows.filter(({ name }) => name.toLocaleLowerCase().includes(wanted))

  // Whoever had the focus on a device that is gone now goes on at the top of the page.
  useEffect(() => {
    if (document.activeElement === document.body) document.getElementById('devices')?.focus({ preventScroll: true })
  }, [devices.length])
  useEffect(() => {
    if (!device) setQuestion(null)
  }, [device])

  return (
    <section aria-labelledby="devices" className="min-w-0">
      <p role="status" className="sr-only">{added.map(one => `${one.name} was added to your devices.`).join(' ')}</p>
      <ul onKeyDown={walk} className={`m-0 grid list-none grid-cols-1 gap-3 p-0 mid:gap-4 ${columns(devices.length)}`}>
        {shown.map(one => {
          const { held, ...files } = move.about(one)
          return (
            <Card
              key={one.id} device={one} held={held} big={devices.length < 3} open={open.includes(one.id)}
              around={{ ...files, connected: connected.includes(one.id), added: added.includes(one), asking, offline }}
              onOpen={() => onOpen(one)} onFolders={() => onFolders(one)} onSend={() => move.send(one)} onWhy={() => onWhy(one.id)}
              onRename={() => setQuestion({ id: one.id, remove: false })} onRemove={() => setQuestion({ id: one.id, remove: true })}
            />
          )
        })}
      </ul>
      {!shown.length && <p role="status" className="break-words text-quiet">No device has “{find.trim()}” in its name.</p>}
      {device && (question?.remove
        ? <Remove key={device.id} device={device} onClose={close} />
        : <Rename key={device.id} device={device} onClose={close} />)}
    </section>
  )
}

/** In a contrast theme every card has an edge, so this one gets the colour of Windows for what is chosen. */
const CHOSEN = 'forced-colors:!outline-4 forced-colors:!outline-[Highlight]'

type CardProps = {
  device: Device
  around: Around
  held?: Held
  /** With one or two devices in a high window there is more room. */
  big: boolean
  /** It has a tab already. */
  open: boolean
  onOpen: () => void
  onFolders: () => void
  onSend: () => void
  onWhy: () => void
  onRename: () => void
  onRemove: () => void
}

function Card({ device, around, held, big, open, onOpen, onFolders, onSend, onWhy, onRename, onRemove }: CardProps) {
  const { id, name, platform } = device
  const [light, words] = standing(device, around)
  const why = grey(device, around) ?? undefined
  const { menu, opener, onContextMenu } = useMenu(`More for ${name}`, [
    { icon: Pencil, label: 'Rename', onSelect: onRename }, { icon: Trash2, label: 'Remove', bad: true, onSelect: onRemove },
  ])
  const edge = held === 'over' ? `bg-accent-deep outline-accent ${CHOSEN}` : held === 'can' ? 'bg-card outline-dashed outline-accent/70'
    : around.added && !held ? `bg-card outline-accent ${CHOSEN}` : 'bg-card outline-transparent'
  // All that can stand here is equally high, so nothing jumps when files come over the window.
  const place = 'mt-auto flex min-h-10 items-center low:min-h-9'
  const press = `flex-1 low:!h-9 ${big ? 'high:!h-12' : ''}`
  return (
    <li
      data-device={id} onContextMenu={onContextMenu}
      className={`relative flex min-w-0 flex-col gap-4 rounded-card border border-transparent p-4 outline outline-2 -outline-offset-2 transition-colors duration-100 low:gap-1.5 low:p-3 ${big ? 'high:gap-8 high:p-6' : ''} ${edge}`}
    >
      <div className="flex min-h-11 items-start gap-3 low:min-h-10">
        <Tile icon={platform === 'windows' ? Monitor : Smartphone} lit={light === 'on'} />
        <div className="min-w-0 flex-1">
          <p title={name} className={`line-clamp-2 break-words text-name font-semibold ${big ? 'high:text-xl' : ''}`}>{name}</p>
          {/* As wide as it can be beside "...", so that "Connections are turned off there" needs one line only. */}
          <div className="-mr-3"><Status light={light}>{words}</Status></div>
        </div>
        <Icon icon={Ellipsis} label={`More for ${name}`} data-do="more" {...opener} className={`-mr-1.5 -mt-1.5 ${held ? 'invisible' : ''}`} />
      </div>
      {held === 'over' || held === 'can'
        ? <p className={`${place} justify-center gap-2 rounded-key px-3 font-semibold ${big ? 'high:min-h-12' : ''} ${held === 'over' ? 'bg-accent text-accent-ink forced-colors:bg-[Highlight] forced-colors:text-[HighlightText] forced-colors:forced-color-adjust-none' : 'text-accent'}`}>
            <FileUp aria-hidden="true" size={18} className="shrink-0" /><span title={held === 'can' ? sending(name)[0] : undefined} className="truncate">{held === 'over' ? HERE : sending(name)[0]}</span>
          </p>
        : held ? <p className={`${place} justify-center text-pretty text-center text-note text-quiet`}>{why}</p>
        : <div className="mt-auto flex gap-2">
            {platform === 'windows' && <Button look={answer(device, around) === 'yes' ? 'main' : 'plain'} aria-label={`${open ? 'Show' : 'Connect to'} ${name}`} data-do="connect" onClick={onOpen} className={press}>{open ? 'Show' : 'Connect'}</Button>}
            <Button off={why} onOff={onWhy} aria-label={`Send files to ${name}`} data-do="send" onClick={onSend} className={`!px-3 ${press}`}>
              <FileUp aria-hidden="true" size={17} />Send files
            </Button>
            {platform === 'windows' && <Icon look="plain" icon={FolderOpen} label={sides.button(name)} off={why} onOff={onWhy} data-do="folders" onClick={onFolders} className={`low:!h-9 ${big ? 'high:!h-12' : ''}`} />}
          </div>}
      {menu}
    </li>
  )
}

/** The arrows go from device to device, and stay on the same button if the next one has it. */
function walk(event: KeyboardEvent<HTMLElement>) {
  if (event.ctrlKey || event.altKey || event.shiftKey || event.metaKey || !(event.target instanceof HTMLElement)) return
  const cards = [...event.currentTarget.children]
  const here = cards.findIndex(card => card.contains(event.target as Node))
  if (here < 0) return
  const next = event.key === 'ArrowLeft' ? cards[here - 1] : event.key === 'ArrowRight' ? cards[here + 1]
    : event.key === 'ArrowUp' ? beside(cards, here, -1) : event.key === 'ArrowDown' ? beside(cards, here, 1) : undefined
  const same = next?.querySelector<HTMLElement>(`[data-do="${event.target.dataset.do}"]`)
  const button = same ?? next?.querySelector<HTMLElement>('button')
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
const stop = () => void others.cancel().catch(() => {})

function Remove({ device: { id, name }, onClose }: { device: Device; onClose: () => void }) {
  const [title, words] = removing(name)
  return <Question title={title} text={words} no="Keep" yes="Remove" doing="Removing…" action={() => others.remove(id)} stop={stop} onClose={onClose} />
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
    if (text.trim() === name || await attempt(() => others.rename(id, text.trim()))) onClose()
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
