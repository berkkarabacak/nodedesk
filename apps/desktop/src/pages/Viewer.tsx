import { useEffect, useLayoutEffect, useReducer, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { viewOf, type View as Look } from '../lib/choices'
import { useFullScreen, type FullScreen } from '../lib/fullscreen'
import { choices, type Choices, type Order } from '../lib/remote'
import { beginning, follow, open } from '../lib/session'
import { useTitle } from '../lib/showing'
import { news, refused } from '../lib/words'
import { useFiles } from './Files'
import { Helper, HelperBar } from './Helper'
import type { Pc } from './home/Devices'
import { Bar, type Controls } from './viewer/Bar'
import { Cover, Dropping, Hint, Lines } from './viewer/Over'

type Props = {
  pc: Pc
  showing: boolean
  /** What somebody chose on this PC. Undefined until that is known, and null if nothing can be kept. */
  kept: Choices | null | undefined
  onLeave: () => void
}

/** The start page knows the choices already. If not, the connection does not wait longer for them, in milliseconds. */
const PATIENCE = 200
/** The bar of full screen comes when the pointer is so near to the upper edge, and stays while it is on the bar. */
const NEAR = 2
const ON_BAR = 64

/** Another PC. */
export default function Viewer({ kept, ...props }: Props) {
  const page = useRef<HTMLDivElement>(null)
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
  const screen = useFullScreen(page, kept?.keys !== false)
  useTitle(props.pc.name)
  return (
    <div ref={page} className="h-screen bg-ground">
      <Connection
        key={attempt} {...props} {...screen} ready={known || late} look={{ ...viewOf(kept, props.pc.id), ...own }}
        touchpad={kept?.touchpad === true} folder={kept?.folder ?? undefined}
        onLook={change => setOwn({ ...own, ...change })} onAgain={() => setAttempt(attempt + 1)}
      />
    </div>
  )
}

type ConnectionProps = Omit<Props, 'kept'> & FullScreen & {
  /** Nothing begins before this. */
  ready: boolean
  look: Look
  touchpad: boolean
  folder?: string
  onLook: (change: Partial<Look>) => void
  onAgain: () => void
}

function Connection({ pc, showing, ready, look, touchpad, folder, full, finger, whole, toggle, onLook, onLeave, onAgain }: ConnectionProps) {
  const bar = useRef<HTMLElement>(null)
  const room = useRef<HTMLDivElement>(null)
  const frame = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const field = useRef<HTMLTextAreaElement>(null)
  const beside = useRef<HTMLDivElement>(null)
  const arrow = useRef<HTMLImageElement>(null)
  const message = useRef<HTMLParagraphElement>(null)
  const session = useRef<ReturnType<typeof open>>(null)
  const [view, tell] = useReducer(follow, beginning)
  const [barOpen, setBarOpen] = useState(false)
  const [helperOpen, setHelperOpen] = useState(false)
  const [hint, setHint] = useState('')
  const hinted = useRef(false)
  const pad = useRef(touchpad)
  useLayoutEffect(() => { pad.current = touchpad }, [touchpad])

  const { link, screen, displays, display, seen, failed, admin } = view
  const { quality, sound } = look
  const text = failed ?? news(link, screen, seen, pc.name)
  const ended = failed !== null || link.state === 'ended'
  const why = link.state === 'ended' ? link.why : null
  const connected = link.state === 'connected'
  const files = useFiles({ pc, view, tell, folder, few: text || helperOpen ? 1 : 3 })
  const give = (order: Order) => session.current?.send({ t: 'helper', order })
  const helper = view.helper && !ended ? { pc: pc.name, ...view.helper, there: connected, give } : null

  useEffect(() => {
    if (!ready) return
    session.current = open(pc.id, {
      room: room.current!, frame: frame.current!, canvas: canvas.current!, field: field.current!, arrow: arrow.current!,
    }, { whole, touchpad: () => pad.current, look: { quality, sound } }, tell)
    return () => {
      session.current?.close()
      session.current = null
    }
    // What is chosen later goes to the same connection, below.
  }, [pc.id, whole, ready])
  useEffect(() => session.current?.look({ quality, sound }), [quality, sound])

  useEffect(() => {
    if (why === 'closed') onLeave()
  }, [why, onLeave])

  useEffect(() => {
    if (showing) return
    session.current?.send({ t: 'pause', on: true })
    return () => session.current?.send({ t: 'pause', on: false })
  }, [showing])

  // Without a picture, nothing may reach the other PC. At the end the keyboard goes to the message and not to a
  // button, because somebody who is still typing would press it.
  useEffect(() => {
    // Whoever is writing to the helper goes on with that.
    if (!text) beside.current?.contains(document.activeElement) || field.current?.focus()
    else if (ended) message.current?.focus()
    else field.current?.blur()
  }, [text, ended])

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
    const shortcut = (event: KeyboardEvent) => {
      if (event.key !== 'Home' || !event.ctrlKey || !event.altKey) return
      event.preventDefault()
      event.stopPropagation()
      flushSync(() => setBarOpen(true))
      bar.current?.querySelector('button')?.focus()
    }
    window.addEventListener('keydown', shortcut, true)
    return () => window.removeEventListener('keydown', shortcut, true)
  }, [])

  useEffect(() => {
    setHint(full ? 'For the controls, move the pointer to the top edge or press Ctrl+Alt+Home.' : '')
  }, [full])
  useEffect(() => {
    if (admin) setHint(refused(admin.all))
  }, [admin])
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
    displays, display, look,
    onDisplay: id => session.current?.send({ t: 'display', id }),
    onLook(change) {
      onLook(change)
      void files.attempt(() => choices.change({ pcs: { [pc.id]: { ...look, ...change } } }))
    },
    helper: helper && { open: helperOpen, toggle: () => { setHelperOpen(!helperOpen); if (helperOpen) back() } },
    onSend: files.can ? files.pick : null,
  } : null
  return (
    <div
      className="relative flex h-full flex-col overflow-hidden"
      // Beside an open list. The keyboard goes back to where it was, and not to nothing.
      onMouseDown={event => event.target === event.currentTarget && event.preventDefault()}
      onPointerMove={event => floats && !event.buttons && setBarOpen(event.clientY < (barOpen ? ON_BAR : NEAR) || inBar())}
    >
      <Bar
        ref={bar} pc={pc.name} controls={controls} full={full} floats={floats} shown={barShown} onLeave={onLeave} onFull={toggle}
        onKeyDown={event => event.key === 'Escape' && back()}
        // While somebody uses it, also in a list that belongs to it, it stays.
        onFocus={() => setBarOpen(true)}
        onBlur={event => bar.current?.contains(event.relatedTarget) || setBarOpen(false)}
      />
      {/* A press beside an open list only closes it. */}
      <div className="flex min-h-0 flex-1 peer-has-[.raised]:pointer-events-none">
        <main
          ref={room} className="relative min-w-0 flex-1 bg-black"
          onMouseDown={event => { event.preventDefault(); back() }}
        >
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
            {text && <Cover text={text} ended={ended} locked={connected && screen === 'locked'} message={message} onLeave={onLeave} onAgain={onAgain} />}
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
