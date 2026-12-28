import { getCurrentWebview } from '@tauri-apps/api/webview'
import { X } from 'lucide-react'
import { useEffect, useState, type ReactNode } from 'react'
import { Button } from '../components/parts'
import { files as received, otherPc, sentence, type Files as Moving, type Job } from '../lib/remote'
import type { News, View } from '../lib/session'
import { DROP, offered, progress } from '../lib/words'

/** So long a good end stays. A bad one waits for the person. */
const READ = 8000

type Props = { pc: string; view: View; tell: (news: News) => void }

/** Sending files to the other PC, and what the person has to know about files. */
export function useFiles({ pc, view, tell }: Props) {
  const [problem, setProblem] = useState('')
  const [over, setOver] = useState(false)
  const [hint, setHint] = useState(false)
  const can = view.files && view.link.state === 'connected'
  // Before the first picture a sentence covers everything, and the hint would be wasted.
  const ready = can && view.seen

  async function attempt(what: () => Promise<void>) {
    setProblem('')
    try {
      await what()
    } catch (error) {
      setProblem(sentence(error))
    }
  }

  function send(what: () => Promise<void>) {
    // Whoever sends something has found out how.
    setHint(false)
    return attempt(what)
  }

  useEffect(() => {
    if (!ready) return
    let gone = false
    received.hint().then(first => gone || setHint(first), () => {})
    return () => {
      gone = true
      setHint(false)
    }
  }, [ready])

  useEffect(() => {
    if (!can) return
    let gone = false
    let stop: (() => void) | undefined
    void getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (gone || payload.type === 'over') return
      setOver(payload.type === 'enter' && payload.paths.length > 0)
      if (payload.type === 'drop' && payload.paths.length) void send(() => otherPc.give(payload.paths))
    }).then(unlisten => {
      stop = unlisten
      if (gone) unlisten()
    }, () => {})
    return () => {
      gone = true
      setOver(false)
      stop?.()
    }
  }, [can])

  const { offer, taken, jobs } = view
  const [what, missing] = offer && !taken ? offered(offer) : [null, null]
  const shown = [jobs.send, jobs.save].filter(files => files !== undefined)
  const bars = (
    <>
      {hint && !over && <Bar end={<Close onClick={() => setHint(false)} />}>{DROP}</Bar>}
      {over && <Bar>Let go to send the files to {pc}.</Bar>}
      {problem && <Bar end={<Close onClick={() => setProblem('')} />}>{problem}</Bar>}
      {shown.map(files => <Job key={files.job} files={files} pc={pc} tell={tell} open={() => void attempt(received.open)} />)}
      {(what || missing) && (
        <Bar
          more={what && missing}
          end={what ? <>
            <Button look="text" onClick={() => tell({ e: 'dismissed', what: 'offer' })}>Dismiss</Button>
            <Button
              look="main"
              onClick={() => {
                tell({ e: 'taken' })
                otherPc.save(offer!.offer).catch(error => setProblem(sentence(error)))
              }}
            >
              Save
            </Button>
          </> : <Close onClick={() => tell({ e: 'dismissed', what: 'offer' })} />}
        >
          {what ?? missing}
        </Bar>
      )}
    </>
  )
  return { can, pick: () => void send(otherPc.pick), bars }
}

type JobProps = { files: Moving; pc: string; tell: (news: News) => void; open: () => void }

function Job({ files, pc, tell, open }: JobProps) {
  const { job, state, bytes, size } = files
  useEffect(() => {
    if (state !== 'done') return
    const timer = setTimeout(tell, READ, { e: 'dismissed', what: job })
    return () => clearTimeout(timer)
  }, [files, state, job, tell])
  if (state !== 'moving') return (
    <Bar
      end={<>
        {state === 'done' && job === 'save' && <Button look="text" className="!text-accent" onClick={open}>Open folder</Button>}
        <Close onClick={() => tell({ e: 'dismissed', what: job })} />
      </>}
    >
      {progress(files, pc)}
    </Bar>
  )
  const part = size ? Math.floor((bytes / size) * 100) : 0
  return (
    <Bar
      end={<Button look="text" onClick={() => void otherPc.stop(job).catch(() => {})}>Cancel</Button>}
      below={<progress aria-label={progress(files, pc)} max={100} value={part} className="block h-1 w-full appearance-none overflow-hidden rounded-full bg-line [&::-webkit-progress-bar]:bg-line [&::-webkit-progress-value]:bg-accent" />}
    >
      {progress(files, pc)}
    </Bar>
  )
}

/** Lies over the lower part of the picture. */
export function Bar({ children, more, end, below }: { children: ReactNode; more?: string | null; end?: ReactNode; below?: ReactNode }) {
  return (
    // A click here must not take the keyboard away from the other PC.
    <div onMouseDown={event => event.preventDefault()} className="max-w-full rounded-card border border-line bg-card/95 px-4 py-2 shadow-2xl">
      <div className="flex min-h-9 items-center gap-2">
        <div className="mr-2 min-w-0">
          <p className="max-w-[28rem] truncate">{children}</p>
          {more && <p className="text-[13px] text-quiet">{more}</p>}
        </div>
        {end}
      </div>
      {below}
    </div>
  )
}

function Close({ onClick }: { onClick: () => void }) {
  return <Button look="text" aria-label="Dismiss" title="Dismiss" onClick={onClick} className="!px-2"><X size={16} /></Button>
}
