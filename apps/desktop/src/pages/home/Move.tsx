import { useCallback, useEffect, useLayoutEffect, useReducer, useRef, useState, type ReactNode } from 'react'
import { useAttempt } from '../../components/attempt'
import { Past } from '../../components/Past'
import { SendTo, Which } from '../../components/SendTo'
import { Strips } from '../../components/Strip'
import { goal, useHeld, type Goal } from '../../lib/drop'
import { choices, files, type Device, type Post, type PostJob, type Remote } from '../../lib/remote'
import { transferSpeeds } from '../../lib/speed'
import { BESIDE, grey, LAND, letGo, type Around, type Notice } from '../../lib/words'

/** Files are held over the window: over this device, or it could take them, or it cannot. */
export type Held = 'over' | 'can' | 'cannot'

/** Everything that the start page knows about files. */
export type Move = {
  /** For the card of a device. */
  about: (device: Device) => { job?: PostJob; older?: boolean; held?: Held }
  /** Somebody pressed "Send files" on a card. */
  send: (device: Device) => void
  /** What went wrong just now, for the line below the title, until `dismiss`. */
  problem: string
  dismiss: () => void
  /** Between the devices and the row of this PC, never over them. */
  strip: ReactNode
  /** "Sent and received". */
  list: ReactNode
  /** Questions. */
  over: ReactNode
}

/** What to send to the device with the id `to`, or to which one these files go. Without files they are chosen afterwards. */
type Asked = { to: string } | { paths?: string[] }

/** Each card has `data-device` with the id of its device, for finding the one below the pointer or with the focus. */
export function useMove(remote: Remote, offline: boolean): Move {
  const { devices, asking } = remote
  const { post, ends, forget } = usePost()
  const folder = useFolder()
  const { problem, attempt, setProblem } = useAttempt()
  const [asked, setAsked] = useState<Asked | null>(null)
  const close = () => setAsked(null)

  const known = ({ id }: Device) => ({
    older: post.older.includes(id), job: post.jobs.find(job => job.with.id === id && job.state === 'moving'),
  })
  const around = (device: Device): Around => ({ ...known(device), offline, asking })
  const why = (device: Device) => grey(device, around(device))

  /** Files were dropped, or somebody wants to choose some. */
  function begin(where: Goal, paths?: string[]) {
    setProblem('')
    if ('no' in where) setProblem(where.no)
    else if ('ask' in where) setAsked({ paths })
    else if (paths) void attempt(() => files.send(where.to.id, paths))
    else setAsked({ to: where.to.id })
  }

  const held = useHeld(() => {
    // Our own question says that files can be dropped on a PC, so it makes room for that. Others want an answer first.
    if (!asked && document.querySelector('dialog[open]')) return false
    close()
    return true
  }, (paths, at) => begin(goal(devices, at, why), paths))

  useCtrlO(() => {
    if (document.querySelector('dialog[open]')) return
    // The button of the PC with the focus also says why it cannot be used now.
    const own = document.activeElement?.closest('[data-device]')?.querySelector<HTMLElement>('[data-do="send"]')
    if (!own) return begin(goal(devices, null, why))
    setProblem('')
    own.click()
  })

  const to = asked && 'to' in asked ? devices.find(({ id }) => id === asked.to) : undefined
  const gone = !!asked && 'to' in asked && !to
  useEffect(() => {
    if (gone) setAsked(null)
  }, [gone])

  return {
    about: device => ({ ...known(device), held: held ? (why(device) ? 'cannot' : held.at === device.id ? 'over' : 'can') : undefined }),
    send: device => begin({ to: device }),
    problem,
    dismiss: () => setProblem(''),
    strip: <Strips jobs={post.jobs} ends={ends} folder={folder} held={held && landing(goal(devices, held.at, why))} attempt={attempt} onDismiss={forget} />,
    list: <Past past={post.past} folder={folder} />,
    over: to
      ? <SendTo pc={to.name} phone={to.platform !== 'windows'} onClose={close} onChoose={folders => { close(); void attempt(() => files.pick(to.id, folders)) }} />
      : asked && !('to' in asked) && (
        <Which devices={devices} around={around} onClose={close} onChoose={device => { close(); begin({ to: device }, asked.paths) }} />
      ),
  }
}

/** What happens if somebody lets go now. */
function landing(where: Goal): { words: Notice; able: boolean } {
  if ('no' in where) return { words: [where.no, ''], able: false }
  return { words: ['to' in where ? letGo(where.to.name) : BESIDE, LAND], able: true }
}

function useCtrlO(onPress: () => void) {
  const now = useRef(onPress)
  useLayoutEffect(() => { now.current = onPress })
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.shiftKey || event.metaKey || event.key.toLowerCase() !== 'o') return
      event.preventDefault()
      if (!event.repeat) now.current()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
}

/** Tells what the native half says, first and whenever it changes. */
function useTold<T>(source: { status: () => Promise<T>; onChange: (tell: (next: T) => void) => Promise<() => void> }, tell: (next: T) => void) {
  useEffect(() => {
    let here = true
    let newer = false
    const listening = source.onChange(next => {
      newer = true
      if (here) tell(next)
    })
    // An answer that was overtaken by a change is old.
    void listening.then(source.status).then(next => { if (here && !newer) tell(next) }, () => {})
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [source, tell])
}

/** `ends` are the ids of what ended while this page was open and was not closed yet. */
type Seen = { post: Post | null; ends: string[] }

function follow({ post, ends }: Seen, next: Post | { forget: string }): Seen {
  if ('forget' in next) return { post, ends: ends.filter(id => id !== next.forget) }
  const going = new Set(next.jobs.map(({ id }) => id))
  // The same one can end again after "Try again".
  const old = new Set(post?.past.map(({ id }) => id))
  for (const { id } of post?.jobs ?? []) old.delete(id)
  // Whoever cancels something here knows it.
  const fresh = next.past.filter(({ id, state, why }) => post && !old.has(id) && !(state === 'cancelled' && !why))
  const now = new Set([...ends, ...fresh.map(({ id }) => id)])
  return { post: next, ends: next.past.map(({ id }) => id).filter(id => now.has(id) && !going.has(id)) }
}

/** Files on their way to and from any device, and what ended while the page was open. */
export function usePost() {
  const [{ post, ends }, tell] = useReducer(follow, { post: null, ends: [] })
  const heard = useCallback((next: Post | { forget: string }) => {
    if (!('forget' in next)) transferSpeeds.add(next.jobs)
    tell(next)
  }, [])
  useTold(files, heard)
  const { jobs = [], past = [], older = [] } = post ?? {}
  return {
    post: { jobs, past, older }, ends: past.filter(({ id }) => ends.includes(id)),
    forget: (id: string) => tell({ forget: id }),
    speed: (pc: string) => transferSpeeds.get(pc, jobs),
  }
}

/** The name of another folder for received files than Downloads. */
export function useFolder(): string | undefined {
  const [folder, setFolder] = useState<string>()
  const [tell] = useState(() => (next: { folder: string | null }) => setFolder(next.folder ?? undefined))
  useTold(choices, tell)
  return folder
}
