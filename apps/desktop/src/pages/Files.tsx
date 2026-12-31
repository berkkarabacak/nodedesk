import { ArrowDownToLine, FileUp, FolderOpen, X } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useAttempt } from '../components/attempt'
import { Button, Icon } from '../components/parts'
import { SendTo } from '../components/SendTo'
import { Strip, Strips } from '../components/Strip'
import { useHeld } from '../lib/drop'
import { files, folders, type Files as Moving, type OtherPc } from '../lib/remote'
import type { News, View } from '../lib/session'
import type { Pc } from '../lib/tabs'
import { copied, DROP, LAND, offered, progress } from '../lib/words'
import { usePost } from './home/Move'

/** So long a good end stays. A bad one waits for the person. */
const READ = 8000

type Props = {
  pc: Pc
  otherPc: OtherPc
  /** Its tab is in front. Files that somebody drops go only there. */
  front: boolean
  view: View
  tell: (news: News) => void
  /** The name of another folder for received files than Downloads. */
  folder?: string
  /** So many lines about files have room. */
  few: number
}

/** Files in the window of another PC: what is sent there, what was copied there, and everything else that is on its way. */
export function useFiles({ pc, otherPc, front, view, tell, folder, few }: Props) {
  const { problem, attempt, setProblem } = useAttempt()
  const { post, ends, forget } = usePost()
  const [asking, setAsking] = useState(false)
  const [hint, setHint] = useState(false)
  const can = front && view.files && view.link.state === 'connected'
  // Before the first picture a sentence covers everything, and the hint would be wasted.
  const ready = can && view.seen
  // It takes files only through its screen, without folders, and they end with the connection.
  const older = !view.door || post.older.includes(pc.id)

  function send(what: () => Promise<void>) {
    // Whoever sends something has found out how.
    setHint(false)
    return void attempt(what)
  }

  useEffect(() => {
    if (!ready) return
    let gone = false
    files.hint().then(first => gone || setHint(first), () => {})
    return () => {
      gone = true
      setHint(false)
    }
  }, [ready])

  useEffect(() => {
    if (!can) setAsking(false)
  }, [can])

  const held = useHeld(() => {
    // Our own question says that files can be dropped here, so it makes room for that.
    if (!asking && document.querySelector('dialog[open]')) return false
    setAsking(false)
    return can
  }, paths => { if (can) send(() => (older ? otherPc.give(paths) : files.send(pc.id, paths))) })

  const { offer, taken, jobs } = view
  const [what, missing] = offer && !taken ? offered(offer) : [null, null]
  const moving = [jobs.save, jobs.send].filter(files => files !== undefined)
  return {
    can,
    attempt,
    pick: () => (older ? send(otherPc.pick) : setAsking(true)),
    /** Brings what is marked there. Null if it does not know how. */
    get: can && !older && view.marks ? () => send(() => folders.marked(pc.id)) : null,
    held: can && !!held,
    question: can && asking && (
      <SendTo pc={pc.name} inside onClose={() => setAsking(false)} onChoose={folders => { setAsking(false); send(() => files.pick(pc.id, folders)) }} />
    ),
    /** Lines about what somebody has to answer or wants to know first. */
    first: <>
      {problem && <Strip over sign="bad" words={[problem, '']} end={<Dismiss what={problem} onClick={() => setProblem('')} />} />}
      {offer && (what || missing) && (
        <Strip
          over sign={ArrowDownToLine} words={what ? [what, [copied(pc.name), missing].filter(Boolean).join(' ')] : [missing!, '']}
          end={<>
            {what && (
              <Button
                look="main"
                onClick={() => {
                  tell({ e: 'taken' })
                  void attempt(() => otherPc.save(offer.offer))
                }}
              >
                Save
              </Button>
            )}
            <Dismiss what={what ?? missing!} onClick={() => tell({ e: 'dismissed', what: 'offer' })} />
          </>}
        />
      )}
      {moving.map(files => <Through key={files.job} files={files} pc={pc.name} otherPc={otherPc} folder={folder} tell={tell} onOpen={() => void attempt(openFolder)} />)}
    </>,
    /** What needs no open screen. It goes on when somebody leaves. */
    strips: <Strips over few={few} jobs={post.jobs} ends={ends} folder={folder} attempt={attempt} onDismiss={forget} />,
    hint: hint && <Strip over sign={FileUp} words={[DROP, LAND]} end={<Dismiss what={DROP} onClick={() => setHint(false)} />} />,
  }
}

const openFolder = () => files.open()

type ThroughProps = { files: Moving; pc: string; otherPc: OtherPc; folder?: string; tell: (news: News) => void; onOpen: () => void }

/** Files that go through the connection of the screen. */
function Through({ files, pc, otherPc, folder, tell, onOpen }: ThroughProps) {
  const { job, state, bytes, size } = files
  const words = progress(files, pc, folder)
  useEffect(() => {
    if (state !== 'done') return
    const timer = setTimeout(tell, READ, { e: 'dismissed', what: job })
    return () => clearTimeout(timer)
  }, [files, state, job, tell])
  if (state === 'moving') return (
    <Strip
      over sign={job === 'send' ? 'up' : 'down'} words={[words, '']} name={words} part={size ? bytes / size : 0}
      end={<Button onClick={() => void otherPc.stop(job).catch(() => {})}>Cancel</Button>}
    />
  )
  return (
    <Strip
      over sign={state === 'done' ? 'done' : 'bad'} words={[words, '']}
      end={<>
        {state === 'done' && job === 'save' && <Button look="main" onClick={onOpen}><FolderOpen aria-hidden="true" size={17} />Open folder</Button>}
        <Dismiss what={words} onClick={() => tell({ e: 'dismissed', what: job })} />
      </>}
    />
  )
}

/** Several can be there at once, so each one says what it takes away. */
const Dismiss = ({ what, onClick }: { what: string; onClick: () => void }) => <Icon icon={X} label="Dismiss" aria-description={what} onClick={onClick} />
