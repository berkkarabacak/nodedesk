import { ArrowLeft, ArrowUp, ChevronRight, Download, File, FileText, Film, Folder as FolderSign, HardDrive, Image, Monitor, Music, RotateCw, type LucideIcon } from 'lucide-react'
import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent } from 'react'
import { useAttempt } from '../components/attempt'
import { Button, card, Icon, Spinner, Title } from '../components/parts'
import { Strips } from '../components/Strip'
import { folders, sentence, type Folder, type Item } from '../lib/remote'
import { transferEstimate } from '../lib/speed'
import type { Pc } from '../lib/tabs'
import { amount, LAND, place, received, sides } from '../lib/words'
import { useFolder, usePost } from './home/Move'

const signs: Record<string, LucideIcon> = {
  desktop: Monitor, documents: FileText, downloads: Download, pictures: Image, music: Music, videos: Film,
}

type Props = {
  pc: Pc
  /** The name of this PC. */
  name: string
  /** Other devices can send something to this PC. */
  access: boolean
  onBack: () => void
}

/** The folders of this PC and of another one beside each other. Copying is all that can be done here. */
export default function Folders({ pc, name, access, onBack }: Props) {
  const { post, ends, forget, speed } = usePost()
  const folder = useFolder()
  const { problem, attempt } = useAttempt()
  // What has just arrived should be there to see, on both sides.
  const over = post.past.map(({ id }) => id).join()

  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('dialog[open]')) return
      onBack()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onBack])

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <main className="flex min-h-0 flex-1 animate-page flex-col overflow-y-auto px-6 pb-4 wide:px-page low:pb-3">
        <header className="flex shrink-0 items-start gap-2 pb-4 pt-4 low:pb-1.5 low:pt-2">
          <Icon icon={ArrowLeft} label="Back" onClick={onBack} className="-ml-2.5 -mt-0.5" />
          <div className="min-w-0">
            <Title className="break-words font-display text-title font-semibold tracking-tight">{sides.button(pc.name)}</Title>
            <p className="mt-1 text-pretty text-soft low:hidden">{sides.top}</p>
          </div>
        </header>
        <p role="alert" className={problem ? 'shrink-0 pb-3 text-fail' : 'sr-only'}>{problem}</p>
        <div className="grid flex-1 grid-cols-1 gap-3 two:min-h-0 two:grid-cols-2 two:grid-rows-[minmax(0,1fr)]">
          <Side
            name={name} here other={pc.name} over={over} lands={LAND} speed={speed(pc.id)}
            onCopy={(path, names) => attempt(() => folders.send(pc.id, path, names))}
          />
          <Side
            key={pc.id} name={pc.name} device={pc.id} other="this PC" over={over} lands={received(folder)} off={access ? undefined : sides.closed} speed={speed(pc.id)}
            onCopy={(path, names) => attempt(() => folders.get(pc.id, path, names))}
          />
        </div>
      </main>
      <Strips jobs={post.jobs} ends={ends} folder={folder} attempt={attempt} onDismiss={forget} />
    </div>
  )
}

type SideProps = {
  name: string
  here?: boolean
  /** The id of the other PC. */
  device?: string
  /** Where copies go. */
  other: string
  /** Changes when files have arrived somewhere. */
  over: string
  lands: string
  /** Bytes a second in the last transfer with the other PC, if known. */
  speed: number
  /** Why nothing can be copied from here now. */
  off?: string
  onCopy: (path: string[], names: string[]) => Promise<boolean>
}

function Side({ name, here = false, device, other, over, lands, speed, off, onCopy }: SideProps) {
  const [path, setPath] = useState<string[]>([])
  const { folder, problem, busy, read } = useFolderOf(device, path, over)
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set())
  const [copying, setCopying] = useState(false)
  const [why, setWhy] = useState('')
  const [title, hint] = [useId(), useId()]
  const box = useRef<HTMLDivElement>(null)

  const items = folder?.items ?? []
  /** For the names of buttons, because both sides have the same ones. */
  const where = here ? 'this PC' : name
  const marked = items.filter(item => chosen.has(item.name))
  const names = marked.map(item => item.name)
  const all = items.length > 0 && names.length === items.length
  const estimate = transferEstimate(marked, speed)

  function go(to: string[]) {
    setPath(to)
    setChosen(new Set())
    setWhy('')
    // The row with the focus is gone then.
    box.current?.focus()
  }
  function choose(item: string, on: boolean) {
    const next = new Set(chosen)
    if (on) next.add(item)
    else next.delete(item)
    setChosen(next)
  }
  async function copy() {
    setCopying(true)
    if (await onCopy(path, names)) setChosen(new Set())
    setCopying(false)
  }

  return (
    <section aria-labelledby={title} className={`${card} flex min-h-72 min-w-0 flex-col overflow-hidden two:min-h-0`}>
      <div className="flex shrink-0 items-center gap-1 px-3 pt-3 low:pt-1.5">
        <h2 id={title} title={name} className="flex min-w-0 flex-1 gap-1.5 pl-1 text-head font-semibold">
          <span className="truncate">{name}</span>{here && <span className="shrink-0 font-normal text-quiet">(this PC)</span>}
        </h2>
        <Icon icon={RotateCw} label={`Look again on ${where}`} onClick={read} />
      </div>
      <div className="flex h-12 shrink-0 items-center gap-1 border-b border-line px-3 pb-1.5">
        {path.length > 0 && <Icon icon={ArrowUp} label={`Up on ${where}`} onClick={() => go(path.slice(0, -1))} />}
        <p title={path.map(place).join(' › ')} className="min-w-0 flex-1 truncate pl-1 text-soft">{path.length ? place(path[path.length - 1], path.length - 1) : 'Folders and disks'}</p>
        {path.length > 0 && items.length > 0 && (
          <label className="flex h-9 shrink-0 items-center gap-2 px-2 text-note text-soft">
            All<Check checked={all} aria-label={`All on ${where}`} onChange={on => setChosen(new Set(on ? items.map(item => item.name) : []))} />
          </label>
        )}
      </div>
      <div
        ref={box} tabIndex={-1} aria-busy={busy} onKeyDown={event => walk(event, () => path.length && go(path.slice(0, -1)))}
        className="min-h-24 flex-1 overflow-y-auto p-1.5"
      >
        {problem ? (
          <div className="p-3">
            <p role="alert" className="text-pretty text-soft">{problem}</p>
            <Button aria-label={`Try again on ${where}`} onClick={read} className="mt-3">Try again</Button>
          </div>
        ) : !folder ? <p role="status" className="flex animate-late items-center gap-3 p-3 text-quiet"><Spinner />Looking…</p>
          : !items.length ? <p role="status" className="p-3 text-quiet">{sides.empty}</p> : (
            <ul aria-label={`On ${name}`} className="m-0 list-none p-0">
              {items.map(item => path.length === 0
                ? <Place key={item.name} item={item} where={where} onOpen={() => go([item.name])} />
                : <Row key={item.name} item={item} where={where} on={chosen.has(item.name)} onChoose={on => choose(item.name, on)} onOpen={() => go([...path, item.name])} />)}
            </ul>
          )}
        {folder?.more && <p className="p-3 text-quiet">{sides.more}</p>}
      </div>
      <div className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1.5 border-t border-line px-4 py-3 low:py-1.5">
        <div className="min-w-40 flex-1">
          <p id={hint} role={why ? 'status' : undefined} className="text-pretty text-note text-quiet">{off && (why || names.length) ? off : lands}</p>
          {estimate && <p className="mt-1 text-pretty text-note text-quiet">{estimate}</p>}
        </div>
        <Button
          look={names.length ? 'main' : 'plain'} busy={copying} disabled={!names.length} off={off} onOff={setWhy} aria-describedby={hint} onClick={() => void copy()}
          aria-label={`Copy ${names.length || ''} to ${other}`.replace('  ', ' ')} className="max-w-full"
        >
          <span title={`Copy to ${other}`} className="truncate">Copy{names.length > 0 && ` ${names.length}`} to {other}</span>
        </Button>
      </div>
    </section>
  )
}

const line = 'flex min-h-10 w-full min-w-0 items-center gap-3 rounded-key border border-transparent px-2.5 text-left transition-colors duration-100 hover:bg-high'

function Place({ item: { name }, where, onOpen }: { item: Item; where: string; onOpen: () => void }) {
  const Sign = signs[name] ?? HardDrive
  return (
    <li>
      <button type="button" data-row aria-label={`${place(name, 0)} on ${where}`} onClick={onOpen} className={line}>
        <Sign aria-hidden="true" size={18} className="shrink-0 text-accent" />
        <span className="min-w-0 flex-1 truncate">{place(name, 0)}</span>
        <ChevronRight aria-hidden="true" size={16} className="shrink-0 text-quiet" />
      </button>
    </li>
  )
}

type RowProps = { item: Item; where: string; on: boolean; onChoose: (on: boolean) => void; onOpen: () => void }

/** A click on a file chooses it, and one on a folder opens it. */
function Row({ item: { name, folder, size }, where, on, onChoose, onOpen }: RowProps) {
  const check = <Check checked={on} onChange={onChoose} aria-label={`${name} on ${where}`} data-row={folder ? undefined : ''} />
  // Thousands of rows are no work for the window as long as nobody sees them.
  const far = '[contain-intrinsic-size:auto_42px] [content-visibility:auto]'
  if (!folder) {
    return (
      <li className={far}>
        <label className={`${line} ${on ? 'bg-high' : ''}`}>
          {check}<File aria-hidden="true" size={18} className="shrink-0 text-quiet" />
          <span title={name} className="min-w-0 flex-1 truncate">{name}</span>
          <span className="shrink-0 text-note text-quiet">{amount(size)}</span>
        </label>
      </li>
    )
  }
  return (
    <li className={`flex items-center rounded-key pl-2.5 ${on ? 'bg-high' : ''} ${far}`}>
      {check}
      <button type="button" data-row aria-label={`Open ${name} on ${where}`} onClick={onOpen} className={line}>
        <FolderSign aria-hidden="true" size={18} className="shrink-0 text-accent" />
        <span title={name} className="min-w-0 flex-1 truncate">{name}</span>
        <ChevronRight aria-hidden="true" size={16} className="shrink-0 text-quiet" />
      </button>
    </li>
  )
}

type CheckProps = { checked: boolean; onChange: (on: boolean) => void; 'aria-label': string; 'data-row'?: string }

const Check = ({ onChange, ...rest }: CheckProps) =>
  <input type="checkbox" onChange={event => onChange(event.target.checked)} className="m-0 h-[18px] w-[18px] shrink-0 accent-accent" {...rest} />

/** The arrows go from row to row, and Backspace goes up. */
function walk(event: KeyboardEvent<HTMLElement>, up: () => void) {
  if (event.ctrlKey || event.altKey || event.shiftKey || event.metaKey) return
  if (event.key === 'Backspace') return up()
  const rows = [...event.currentTarget.querySelectorAll<HTMLElement>('[data-row]')]
  const now = document.activeElement?.closest('li')
  const here = rows.findIndex(row => now?.contains(row))
  const next = { ArrowDown: here + 1, ArrowUp: here - 1, Home: 0, End: rows.length - 1 }[event.key]
  if (next === undefined) return
  event.preventDefault()
  rows[Math.min(Math.max(next, 0), rows.length - 1)]?.focus()
}

/** What is in this folder. An answer that comes after somebody went on does not count any more. */
function useFolderOf(device: string | undefined, path: string[], over: string) {
  const [state, setState] = useState<{ key: string; folder?: Folder; problem?: string }>({ key: '' })
  const [turn, setTurn] = useState(0)
  const [busy, setBusy] = useState(false)
  const key = JSON.stringify(path)
  useEffect(() => {
    let here = true
    setBusy(true)
    const done = (next: { folder?: Folder; problem?: string }) => {
      if (!here) return
      setState({ key, ...next })
      setBusy(false)
    }
    folders.list(device ?? null, JSON.parse(key) as string[]).then(folder => done({ folder }), error => done({ problem: sentence(error) }))
    return () => { here = false }
  }, [device, key, over, turn])
  const read = useCallback(() => {
    // Whoever tries again sees that something happens.
    setState(state => (state.problem ? { key: '' } : state))
    setTurn(turn => turn + 1)
  }, [])
  return { folder: state.key === key ? state.folder : undefined, problem: state.key === key ? state.problem : undefined, busy, read }
}
