import { ArrowDownLeft, ArrowUpRight, CircleAlert, CircleCheck, FolderOpen, Pause, X, type LucideIcon } from 'lucide-react'
import { useEffect, useLayoutEffect, useRef, useState, type ComponentProps, type ReactNode } from 'react'
import { files, type PostJob, type PostPast } from '../lib/remote'
import { finished, more, toward, underway, what, type Notice } from '../lib/words'
import type { Attempt } from './attempt'
import { useFocusKept } from './focus'
import { Button, Icon } from './parts'
import { bad } from './Past'

/** So many lines are there before somebody wants to see all. */
const FEW = 3
/** What ended well goes away by itself. The list keeps it. */
const LONG_ENOUGH = 8000

const signs = { up: ArrowUpRight, down: ArrowDownLeft, done: CircleCheck, bad: CircleAlert }

type StripProps = Omit<ComponentProps<'li'>, 'title' | 'part'> & {
  sign: keyof typeof signs | LucideIcon
  /** It lies over the picture of another PC and not at the lower edge of the page. */
  over?: boolean
  /** The two lines of text. */
  words: Notice
  /** From 0 to 1. */
  part?: number
  /** For the progress, because a title changes all the time. */
  name?: string
  end?: ReactNode
}

const EDGE = 'min-h-16 border-t border-line px-6 py-2.5 wide:px-page low:min-h-14 low:py-1.5'
/**
 * With very large letters there is little height. Then the lines scroll, and the devices above keep some room. What gets
 * the focus keeps a little room above and below, for the line around it.
 */
const FLAT = 'scroll-py-2 [@media(max-height:420px)]:max-h-[40vh] [@media(max-height:420px)]:overflow-y-auto'
const OVER = 'mt-2 w-[30rem] max-w-full overflow-hidden rounded-card border border-transparent py-3 pl-4 pr-3 shadow-over low:py-2'

/** One line about files, or about something else that is on its way. */
export function Strip({ sign, over = false, words: [title, text], part, name, end, ...rest }: StripProps) {
  const Sign = typeof sign === 'string' ? signs[sign] : sign
  return (
    <li {...rest} className={`relative flex shrink-0 animate-strip items-center gap-3 bg-card ${over ? OVER : EDGE}`}>
      {part !== undefined && <progress aria-label={name} max={1} value={part} className={`absolute inset-x-0 block h-[3px] w-full appearance-none bg-top [&::-webkit-progress-bar]:bg-top [&::-webkit-progress-value]:rounded-r-full [&::-webkit-progress-value]:bg-accent forced-colors:h-1.5 ${over ? 'top-0' : '-top-px'}`} />}
      <span aria-hidden="true" className={`grid h-9 w-9 shrink-0 place-items-center rounded-key ${sign === 'bad' ? 'bg-fail-deep text-fail' : 'bg-accent-deep text-accent'}`}><Sign size={18} /></span>
      <div className="min-w-0 flex-1">
        <p title={title} className="line-clamp-2 break-words font-semibold">{title}</p>
        {text && <p title={text} className="line-clamp-2 break-words text-note text-quiet">{text}</p>}
      </div>
      {end && <div className="flex shrink-0 items-center gap-1">{end}</div>}
    </li>
  )
}

type StripsProps = {
  jobs: PostJob[]
  /** What ended while somebody could see it. */
  ends: PostPast[]
  folder?: string
  /** While files are held over the window, only this line is there. So the page above keeps its place. */
  held?: { words: Notice; able: boolean } | null
  /** They lie over the picture of another PC. */
  over?: boolean
  /** So many lines have room. */
  few?: number
  attempt: Attempt
  onDismiss: (id: string) => void
}

/** Files on their way and how they ended. */
export function Strips({ jobs, ends, folder, held, over = false, few = FEW, attempt, onDismiss }: StripsProps) {
  const kept = useFocusKept()
  const [all, setAll] = useState(false)
  const rows = useRef<HTMLUListElement>(null)
  // The button is gone then, so whoever pressed it with the keyboard goes on at the first new line.
  useLayoutEffect(() => {
    if (all) rows.current?.querySelector<HTMLElement>('[tabindex="-1"]')?.focus()
  }, [all])
  const count = jobs.length + ends.length
  useEffect(() => {
    if (count <= few) setAll(false)
  }, [count, few])

  const lines = [
    ...jobs.filter(({ state }) => state !== 'waiting'), ...ends, ...jobs.filter(({ state }) => state === 'waiting'),
  ].slice(0, all ? undefined : few)
  /** What comes after this one and has no line of its own that says so. */
  const behind = (job: PostJob) => jobs.find(one => one !== job && one.state === 'waiting' && !one.why && one.with.id === job.with.id && !lines.includes(one))
  const hidden = count - lines.length

  return (
    <div {...kept} className={`shrink-0 ${over ? '' : FLAT}`}>
      <Reader jobs={jobs} ends={ends} folder={folder} />
      {(held || count > 0) && (
        <section aria-label="Files on their way">
          <ul ref={rows} className={`m-0 list-none p-0 ${over ? 'grid grid-cols-1 justify-items-center' : ''} ${all && !held ? `max-h-[50vh] scroll-py-2 overflow-y-auto ${over ? 'pointer-events-auto mx-auto w-[36rem] max-w-full pb-2 [scrollbar-gutter:stable_both-edges]' : '[@media(max-height:420px)]:max-h-none'}` : ''}`}>
            {held
              ? <Strip sign={held.able ? 'up' : 'bad'} words={held.words} />
              : lines.map((line, n) => 'at' in line
                ? <End key={line.id} over={over} tabIndex={n === few ? -1 : undefined} past={line} folder={folder} attempt={attempt} onDismiss={() => onDismiss(line.id)} />
                : <Going key={line.id} over={over} tabIndex={n === few ? -1 : undefined} job={line} behind={behind(line)} attempt={attempt} />)}
          </ul>
          {!held && hidden > 0 && (
            <div className={`flex items-center gap-3 bg-card text-soft ${over ? 'pointer-events-auto mx-auto mt-2 w-[30rem] max-w-full rounded-card border border-transparent pl-4 pr-3 shadow-over' : 'border-t border-line px-6 wide:px-page'}`}>
              <p className="flex-1 pl-12">{more(hidden)}</p>
              <Button look="text" onClick={() => setAll(true)} className={`!px-3 focus-visible:-outline-offset-2 ${over ? '' : '-mr-[13px] forced-colors:!mr-0'}`}>Show all</Button>
            </div>
          )}
        </section>
      )}
    </div>
  )
}

type LineProps = { over: boolean; attempt: Attempt; tabIndex?: number }

function Going({ job, behind, over, attempt, tabIndex }: LineProps & { job: PostJob; behind?: PostJob }) {
  const { id, out, bytes, size, state, why } = job
  const name = `${what(job)} ${toward(job)}`
  // What only waits and has not begun has no line, because nothing of it moves.
  const part = size > 0 && (state === 'moving' || state === 'reading' || bytes > 0) ? Math.min(bytes / size, 1) : undefined
  return (
    <Strip
      sign={out ? 'up' : 'down'} over={over} words={underway(job, behind)} part={part} name={name} tabIndex={tabIndex}
      end={<>
        {out && state === 'moving' && <Icon icon={Pause} label="Pause" aria-label={`Pause ${name}`} className="[&_svg]:fill-current" onClick={() => attempt(() => files.pause(id, true))} />}
        {why === 'paused' && <Button look="main" aria-label={`Go on: ${name}`} onClick={() => attempt(() => files.pause(id, false))}>Go on</Button>}
        {why === 'far' && <Button aria-label={`Send anyway: ${name}`} onClick={() => attempt(() => files.anyway(id))}>Send anyway</Button>}
        <Button aria-label={`Cancel ${name}`} onClick={() => attempt(() => files.cancel(id))}>Cancel</Button>
      </>}
    />
  )
}

function End({ past, folder, over, attempt, tabIndex, onDismiss }: LineProps & { past: PostPast; folder?: string; onDismiss: () => void }) {
  const { id, out, state, open, again } = past
  const name = `${what(past)} ${toward(past)}`
  const wrong = bad(past)
  // It does not go away below somebody's pointer or focus.
  const [pointed, setPointed] = useState(false)
  const [focused, setFocused] = useState(false)
  const stays = wrong || pointed || focused
  useEffect(() => {
    if (stays) return
    const timer = setTimeout(onDismiss, LONG_ENOUGH)
    return () => clearTimeout(timer)
    // Each time the page is drawn, `onDismiss` is another function that does the same.
  }, [stays, id])
  return (
    <Strip
      sign={wrong ? 'bad' : state === 'done' ? 'done' : out ? 'up' : 'down'} over={over} words={finished(past, folder)} tabIndex={tabIndex}
      onPointerEnter={() => setPointed(true)} onPointerLeave={() => setPointed(false)}
      onFocus={() => setFocused(true)} onBlur={() => setFocused(false)}
      end={<>
        {again && <Button aria-label={`Try again: ${name}`} onClick={async () => void (await attempt(() => files.again(id)) && onDismiss())}>Try again</Button>}
        {open && (
          <Button look="main" aria-label={`Open folder with ${what(past)}`} onClick={() => void attempt(() => files.open(id))}>
            <FolderOpen aria-hidden="true" size={17} />Open folder
          </Button>
        )}
        <Icon icon={X} label="Dismiss" aria-description={name} onClick={onDismiss} className="-mr-2" />
      </>}
    />
  )
}

/** Reads out what begins, waits and ends, and not every percent. It is there before anything comes into it, otherwise it might not be read. */
function Reader({ jobs, ends, folder }: Pick<StripsProps, 'jobs' | 'ends' | 'folder'>) {
  return (
    <div role="status" aria-atomic="false" className="sr-only">
      {jobs.map(job => {
        const [title, text] = underway(job)
        const said = job.state === 'moving' ? `${what(job)} ${toward(job)}` : job.why === 'paused' ? title : job.state === 'waiting' ? (job.why ? `${title}. ${text}` : title) : text
        return <p key={job.id}>{said}</p>
      })}
      {ends.map(past => <p key={past.id + ' over'}>{finished(past, folder).join('. ')}</p>)}
    </div>
  )
}
