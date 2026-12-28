import { ArrowDownLeft, ArrowUpRight, CircleAlert, FolderOpen } from 'lucide-react'
import { useLayoutEffect, useRef, useState } from 'react'
import { files, type PostPast } from '../lib/remote'
import { ago, openFolder, received, told, toward, what } from '../lib/words'
import { useAttempt } from './attempt'
import { useFocusKept } from './focus'
import { Group } from './Group'
import { Button, Icon } from './parts'

/** So many lines are there before somebody wants to see all. */
const FEW = 5

/** Whether something did not arrive, also if the rest did. */
export const bad = ({ state, failed }: PostPast) => state === 'failed' || (state === 'done' && failed > 0)

/** "Sent and received". `folder` is the name of another folder than Downloads. */
export function Past({ past, folder }: { past: PostPast[]; folder?: string }) {
  const { problem, busy, attempt } = useAttempt()
  const kept = useFocusKept()
  const [all, setAll] = useState(false)
  const rows = useRef<HTMLDivElement>(null)
  // The button is gone then, so whoever pressed it with the keyboard goes on at the first new line.
  useLayoutEffect(() => {
    if (all) rows.current?.querySelector<HTMLElement>('[tabindex="-1"]')?.focus()
  }, [all])
  const act = (action: () => Promise<unknown>) => { if (!busy) void attempt(action) }
  const shown = all ? past : past.slice(0, FEW)

  return (
    <section aria-labelledby="files" {...kept} className="mt-6 wide:mt-7 low:mt-3 full:!mt-0 full:rounded-card full:bg-low full:px-4 full:pb-4 full:pt-2">
      <div className="mb-1.5 flex flex-wrap items-center justify-end gap-x-1 low:mb-1">
        <h2 id="files" className="mr-auto text-head font-semibold">Sent and received</h2>
        {past.length > 0 && <Button look="text" onClick={() => act(files.clear)} className="!px-3">Clear</Button>}
        <Button look="text" title={openFolder(folder)} onClick={() => act(files.open)} className="-mr-[13px] !px-3 full:-mr-1 forced-colors:!mr-0">
          <FolderOpen aria-hidden="true" size={17} /><span className="max-w-60 truncate">{openFolder(folder)}</span>
        </Button>
      </div>
      <p role="status" className="text-pretty text-fail [&:not(:empty)]:mb-2">{problem}</p>
      {past.length > 0
        ? <div ref={rows}>
            <Group list>{shown.map((one, n) => <Line key={one.id} past={one} folder={folder} start={n === FEW} act={act} />)}</Group>
            {shown.length < past.length && <Button look="text" onClick={() => setAll(true)} className="mt-1 w-full">Show all</Button>}
          </div>
        : <p className="break-words text-quiet full:pb-1">{received(folder)}</p>}
    </section>
  )
}

type LineProps = {
  past: PostPast
  folder?: string
  /** The focus can go here. */
  start: boolean
  act: (action: () => Promise<unknown>) => void
}

/** Two lines of text at every width, so that the eye never has to jump over a gap. Only a reason may need more, because it has to be read. */
function Line({ past, folder, start, act }: LineProps) {
  const { id, out, state, at, open, again, left } = past
  const wrong = bad(past)
  const fresh = state === 'done' && !wrong && ago(at) === 'just now'
  const Sign = wrong ? CircleAlert : out ? ArrowUpRight : ArrowDownLeft
  const name = `${what(past)} ${toward(past)}`
  const text = told(past, folder)
  return (
    <li tabIndex={start ? -1 : undefined} className="flex min-h-[60px] items-center gap-3 border border-transparent bg-card py-2 pl-4 pr-3">
      <span aria-hidden="true" className={`grid h-9 w-9 shrink-0 place-items-center rounded-key ${wrong ? 'bg-fail-deep text-fail' : fresh ? 'bg-accent-deep text-accent' : 'bg-high text-soft'}`}><Sign size={18} /></span>
      <div className="min-w-0 flex-1">
        <p title={name} className="flex gap-1.5"><span className="truncate font-semibold">{what(past)}</span> <span className="max-w-[50%] shrink-0 truncate text-soft">{toward(past)}</span></p>
        <p title={text} className={`text-note ${wrong || left ? 'line-clamp-3 break-words' : 'truncate'} ${wrong ? 'text-fail' : fresh ? 'text-accent' : 'text-quiet'}`}>{text}</p>
      </div>
      {again && <Button look="text" aria-label={`Try again: ${name}`} onClick={() => act(() => files.again(id))} className="!px-3">Try again</Button>}
      {open && <Icon icon={FolderOpen} label={`Open the folder with ${what(past)}`} onClick={() => act(() => files.open(id))} />}
    </li>
  )
}
