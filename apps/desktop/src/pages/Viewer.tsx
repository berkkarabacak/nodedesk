import { useEffect, useLayoutEffect, useReducer, useRef, useState, type Dispatch, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { chosenTab, inTabs } from '../components/focus'
import { viewOf, type View as Look } from '../lib/choices'
import { microphoneStarts } from '../lib/devices'
import type { FullScreen } from '../lib/fullscreen'
import { jumps, shown } from '../lib/jumps'
import { choices, onFront, pcIn, type Choices, type Order, type OtherPc } from '../lib/remote'
import { beginning, follow, open } from '../lib/session'
import type { Going, Pc, Turn } from '../lib/tabs'
import { apart, lit as unveiled, news, pictureSaved, refused, unheard as silence } from '../lib/words'
import type { Zoom } from '../lib/zoom'
import { useFiles } from './Files'
import { Helper, HelperBar } from './Helper'
import { Bar, type Controls } from './viewer/Bar'
import { Cover, Dropping, Hint, Lines } from './viewer/Over'
import { useSound } from './viewer/useSound'

type Props = {
  /** The number of its tab. */
  tab: number
  pc: Pc
  /** The tab is in front. The others stay connected, but they get no pictures and no sound. */
  front: boolean
  /** Somebody can see this window. */
  showing: boolean
  /** The list of all tabs, for the bar. */
  tabs: ReactNode
  /** Now there is another PC to go to, and the person may not know how. */
  several: boolean
  screen: FullScreen
  /** In full screen: the bar has come. It stays while somebody goes from tab to tab. */
  barOpen: boolean
  onBar: (open: boolean) => void
  /** What somebody chose on this PC. Undefined until that is known, and null if nothing can be kept. */
  kept: Choices | null | undefined
  turn: Dispatch<Turn>
  /** Another window has shown it until now, and its connection goes on. */
  handed: boolean
  /** It goes into another window now: a tab into one of its own, and from there back. */
  out: { pulled: boolean } | null
  /** This window has only this PC. */
  own?: boolean
  /** Hides what only the installed app can do. */
  browser?: boolean
}

/** The start page knows the choices already. If not, the connection does not wait longer for them, in milliseconds. */
const PATIENCE = 200
/** The bar of full screen comes when the pointer is so near to the upper edge, and stays while it is on the bar. */
const NEAR = 2
const ON_BAR = 64

/** Another PC. */
export default function Viewer({ kept, ...props }: Props) {
  // The goodbye of one attempt comes before the hello of the next.
  const [otherPc] = useState(() => pcIn(props.tab))
  const [attempt, setAttempt] = useState(0)
  // What was chosen here counts at once, and also if it cannot be kept.
  const [own, setOwn] = useState<Partial<Look>>({})
  const [late, setLate] = useState(false)
  const known = kept !== undefined
  useEffect(() => {
    if (known) return
    const timer = setTimeout(setLate, PATIENCE, true)
    return () => clearTimeout(timer)
  }, [known])
  return (
    // As large as the one in front, so that its pictures fit as soon as somebody comes back.
    <div inert={!props.front} className={`absolute inset-0 bg-ground ${props.front ? '' : 'invisible'}`}>
      <Connection
        key={attempt} {...props} handed={props.handed && !attempt} otherPc={otherPc} ready={known || late} look={{ ...viewOf(kept, props.pc.id), ...own }}
        onward={jumps(kept, [])[0].keys} mine={kept?.mine ?? []} touchpad={kept?.touchpad === true} shared={kept ? kept.clipboard : null} folder={kept?.folder ?? undefined}
        onLook={change => setOwn({ ...own, ...change })} onAgain={() => setAttempt(attempt + 1)}
      />
    </div>
  )
}

type ConnectionProps = Omit<Props, 'kept'> & {
  otherPc: OtherPc
  /** Nothing begins before this. */
  ready: boolean
  look: Look
  mine: Choices['mine']
  /** The keys for the next open PC. Empty if there are none. */
  onward: string
  touchpad: boolean
  /** This PC shares its clipboard. Null if that is not known. */
  shared: boolean | null
  folder?: string
  onLook: (change: Partial<Look>) => void
  onAgain: () => void
}

function Connection({
  tab, pc, front, showing, tabs, several, handed, out, own = false, browser = false, screen: { full, finger, whole, toggle }, barOpen, onBar, turn, otherPc,
  ready, look, mine, onward, touchpad, shared, folder, onLook, onAgain,
}: ConnectionProps) {
  const bar = useRef<HTMLElement>(null)
  const room = useRef<HTMLDivElement>(null)
  const frame = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const field = useRef<HTMLTextAreaElement>(null)
  const beside = useRef<HTMLDivElement>(null)
  const arrow = useRef<HTMLImageElement>(null)
  const message = useRef<HTMLParagraphElement>(null)
  const session = useRef<ReturnType<typeof open>>(null)
  const [view, tell] = useReducer(follow, pc.id, id => ({ ...beginning, talks: microphoneStarts(id) }))
  const [helperOpen, setHelperOpen] = useState(false)
  const [hint, setHint] = useState('')
  const hinted = useRef(false)
  const [zoom, setZoom] = useState<Zoom>('fit')
  const pad = useRef(touchpad)
  const again = useRef(onAgain)
  useLayoutEffect(() => { pad.current = touchpad; again.current = onAgain })

  const { link, screen, displays, display, seen, speed, failed, admin, lit, shares, unheard } = view
  const { quality, sound, silent } = look
  const text = failed ?? news(link, screen, seen, pc.name, view.waking)
  const ended = failed !== null || link.state === 'ended'
  const why = link.state === 'ended' ? link.why : null
  const connected = link.state === 'connected'
  const files = useFiles({ pc, otherPc, front, view, tell, folder, few: text || helperOpen ? 1 : 3 })
  const give = (order: Order) => session.current?.send({ t: 'helper', order })
  const helper = !browser && view.helper && !ended ? { pc: pc.name, ...view.helper, there: connected, give } : null

  useEffect(() => {
    if (!ready) return
    session.current = open(otherPc, pc.id, {
      room: room.current!, frame: frame.current!, canvas: canvas.current!, field: field.current!, arrow: arrow.current!,
    }, { whole, touchpad: () => pad.current, look: { quality, sound, silent }, handed, onLost: () => again.current() }, tell)
    return () => {
      session.current?.close()
      session.current = null
    }
    // What is chosen later goes to the same connection, below.
  }, [otherPc, pc.id, whole, handed, ready])
  useEffect(() => session.current?.look({ quality, sound, silent }), [quality, sound, silent])
  useEffect(() => session.current?.zoom(zoom), [zoom])

  const going: Going = ended ? 'over' : connected ? 'on' : 'busy'
  useEffect(() => turn({ t: 'going', tab, going }), [turn, tab, going])
  useEffect(() => {
    if (why === 'closed') turn({ t: 'close', tab })
  }, [why, turn, tab])

  const seeing = front && showing && !view.out
  useEffect(() => {
    if (seeing) return
    session.current?.send({ t: 'pause', on: true })
    return () => session.current?.send({ t: 'pause', on: false })
    // A connection that begins only now has to hear it too.
  }, [seeing, ready])

  // After the pause is over, and before the next one begins.
  const heard = useSound({ session, otherPc, id: pc.id, view, tell, live: connected && seeing, latest: useLatest(tab), browser })

  // First the page hears its last word, and then the next one gets everything that this one knows by then.
  const leaves = !!out
  useEffect(() => {
    if (!leaves) return
    otherPc.out().then(async there => {
      if (there) return
      await otherPc.hand(null, false)
      turn({ t: 'close', tab })
    }).catch(() => {})
  }, [leaves])
  // After everything above has let go of the microphone.
  useEffect(() => {
    if (!view.out) return
    void session.current?.hand(view, !!out?.pulled).catch(() => otherPc.disconnect()).catch(() => {}).then(() => turn({ t: 'close', tab }))
  }, [view.out])

  // Without a picture, nothing may reach the other PC. At the end the keyboard goes to the message and not to a
  // button, because somebody who is still typing would press it.
  useEffect(() => {
    if (!front) return field.current?.blur()
    if (inTabs()) return chosenTab(bar.current)?.focus()
    const take = () => {
      // Whoever is writing to the helper goes on with that.
      if (!text) beside.current?.contains(document.activeElement) || field.current?.focus()
      else if (ended) message.current?.focus()
      else field.current?.blur()
    }
    // Somebody is choosing another PC meanwhile, and that list would close.
    const list = bar.current?.querySelector('[role=menu]')
    if (!list) return take()
    const gone = new MutationObserver(() => {
      if (list.isConnected) return
      gone.disconnect()
      if (document.activeElement === document.body) take()
    })
    gone.observe(bar.current!, { childList: true, subtree: true })
    return () => gone.disconnect()
  }, [text, ended, front])

  /** The keys go to the other PC again, unless a sentence covers it. */
  const back = () => { if (!text) field.current?.focus() }

  // Whoever has closed the panel still wants to know how it ended.
  const doing = view.helper?.state
  const did = useRef(doing)
  useEffect(() => {
    if (did.current === 'working' && doing === 'ready') setHelperOpen(true)
    did.current = doing
  }, [doing])

  // The way out for somebody who has only a keyboard.
  useEffect(() => {
    if (!front) return
    const shortcut = (event: KeyboardEvent) => {
      if (event.key !== 'Home' || !event.ctrlKey || !event.altKey) return
      event.preventDefault()
      event.stopPropagation()
      flushSync(() => onBar(true))
      chosenTab(bar.current)?.focus()
    }
    window.addEventListener('keydown', shortcut, true)
    return () => window.removeEventListener('keydown', shortcut, true)
  }, [front, onBar])

  useEffect(() => {
    setHint(full ? 'For the controls, move the pointer to the top edge or press Ctrl+Alt+Home.' : '')
  }, [full])
  // Said as soon as there is something to change to.
  useEffect(() => {
    if (several && front && onward) setHint(`Press ${shown(onward)} to go to the next tab.`)
  }, [several])
  useEffect(() => {
    if (admin) setHint(refused(admin.all))
  }, [admin])
  useEffect(() => {
    if (lit) setHint(unveiled(pc.name, lit.was))
  }, [lit])
  useEffect(() => {
    if (!shares) setHint(apart(pc.name))
  }, [shares])
  useEffect(() => {
    if (unheard) setHint(silence(pc.name))
  }, [unheard])
  useEffect(() => {
    const timer = setTimeout(setHint, 6000, '')
    return () => clearTimeout(timer)
  }, [hint])
  /** Somebody without a mouse looks for the controls with this key. */
  function onTab() {
    if (hinted.current || full) return
    hinted.current = true
    setHint(`Your keys go to ${pc.name}. For the controls, press Ctrl+Alt+Home.`)
  }

  // A finger cannot move along the top edge without touching it, so the controls stay for whoever has no mouse.
  const floats = full && !finger
  const barShown = !floats || barOpen || !!text
  const inBar = () => !!bar.current?.contains(document.activeElement)
  // Another screen may show something when this one does not.
  const controls: Controls | null = connected && displays.length && (seen || screen !== 'shown') ? {
    pc: pc.name, displays, display, look, zoom, speed, road: view.road, silences: view.quiet, sound: heard,
    clipboard: {
      pc: pc.name, shared, there: shares, get: otherPc.board, nth: view.boards, textOnly: browser,
      share: on => void files.attempt(() => choices.change({ clipboard: on })),
    },
    dark: view.dims ? {
      on: view.dark !== 'off',
      turn(on) {
        tell({ e: 'dark', on })
        session.current?.send({ t: 'dark', on })
      },
    } : null,
    onDisplay: id => session.current?.send({ t: 'display', id }),
    onLook(change) {
      onLook(change)
      void files.attempt(() => choices.change({ pcs: { [pc.id]: { ...look, ...change } } }))
    },
    onZoom: setZoom,
    move: browser ? null : { own, go: () => turn({ t: 'out', tab, pulled: false }) },
    mine,
    onKeys(keys) {
      const press = (down: boolean) => (vk: number) => session.current?.send({ t: 'input', event: { k: 'key', vk, down } })
      keys.forEach(press(true))
      ;[...keys].reverse().forEach(press(false))
      // What is typed next is for the other PC as well.
      back()
    },
    onPicture: () => void files.attempt(async () => {
      const picture = await session.current?.picture()
      if (picture) setHint(pictureSaved(await otherPc.keep(await picture.arrayBuffer(), new Date()), folder))
      back()
    }),
    helper: helper && { open: helperOpen, toggle: () => { setHelperOpen(!helperOpen); if (helperOpen) back() } },
    onSend: files.can ? files.pick : null,
    onGet: files.get,
  } : null
  return (
    <div
      className="relative flex h-full flex-col overflow-hidden"
      // Beside an open list. The keyboard goes back to where it was, and not to nothing.
      onMouseDown={event => event.target === event.currentTarget && event.preventDefault()}
      onPointerMove={event => floats && !event.buttons && onBar(event.clientY < (barOpen ? ON_BAR : NEAR) || inBar())}
    >
      <Bar
        ref={bar} tabs={tabs} controls={controls} full={full} floats={floats} shown={barShown} onFull={toggle}
        onKeyDown={event => event.key === 'Escape' && back()}
        // While somebody uses it, also in a list that belongs to it, it stays.
        onFocus={() => onBar(true)}
        onBlur={event => bar.current?.contains(event.relatedTarget) || onBar(false)}
      />
      {/* A press beside an open list only closes it. */}
      <div className="flex min-h-0 flex-1 peer-has-[.raised]:pointer-events-none">
        <main
          ref={room} className="relative min-w-0 flex-1 overflow-hidden bg-black"
          onMouseDown={event => { event.preventDefault(); back() }}
        >
          {front && <h1 className="sr-only">{pc.name}</h1>}
          {/* Before the picture, because the Tab key goes to the other PC from there on. */}
          <Lines
            first={files.first} files={files.strips}
            last={<>
              {helper && !helperOpen && <HelperBar {...helper} onOpen={() => setHelperOpen(true)} />}
              {files.hint}
            </>}
          />
          <div ref={frame} className={`absolute overflow-hidden ${text ? 'pointer-events-none opacity-30' : ''}`}>
            <canvas ref={canvas} width={0} height={0} className="h-full w-full" />
            <img ref={arrow} alt="" hidden className="pointer-events-none absolute max-w-none" />
            <textarea
              ref={field} tabIndex={text ? -1 : 0} data-rest={text ? undefined : true}
              autoComplete="off" autoCapitalize="off" autoCorrect="off" spellCheck={false}
              aria-label={`Screen of ${pc.name}. Your keys go there. Press Ctrl, Alt and Home together for the controls.`}
              onKeyDown={event => event.key === 'Tab' && onTab()}
              className="absolute inset-0 h-full w-full touch-none resize-none overflow-hidden bg-transparent text-transparent caret-transparent outline-none"
            />
          </div>
          <div role="status">
            {text && <Cover text={text} ended={ended} locked={connected && screen === 'locked'} message={message} onLeave={() => turn({ t: 'close', tab })} onAgain={onAgain} />}
          </div>
          <Hint shown={!!hint && !text && !(full && barShown)}>{hint}</Hint>
          {files.held && <Dropping pc={pc.name} />}
        </main>
        <div ref={beside} className="contents">
          {helper && helperOpen && <Helper {...helper} onClose={() => { setHelperOpen(false); back() }} onDone={back} />}
        </div>
      </div>
      {files.question}
    </div>
  )
}

/** Whether the person has used no other PC since, in whichever window. A new one is in front. */
function useLatest(tab: number): boolean {
  const [latest, setLatest] = useState(true)
  useEffect(() => {
    let here = true
    const listening = onFront(front => here && setLatest(front === tab))
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [tab])
  return latest
}
