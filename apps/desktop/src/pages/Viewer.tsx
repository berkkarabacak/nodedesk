import { ArrowLeft, FileUp, Lock, Maximize, Minimize, Sparkles, Unplug, Volume2, VolumeX } from 'lucide-react'
import { useEffect, useReducer, useRef, useState, type MouseEvent, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { Button, Spinner } from '../components/parts'
import { useFullScreen, type FullScreen } from '../lib/fullscreen'
import type { Order, Quality } from '../lib/remote'
import { beginning, follow, open } from '../lib/session'
import { news, refused } from '../lib/words'
import { useFiles } from './Files'
import { Helper, HelperBar } from './Helper'
import type { Pc } from './home/Devices'

type Props = { pc: Pc; showing: boolean; onLeave: () => void }

const qualities: [Quality, string][] = [
  ['auto', 'Automatic quality'], ['saver', 'Less data'], ['sharp', 'Sharpest picture'],
]

/** Another PC. */
export default function Viewer(props: Props) {
  const page = useRef<HTMLDivElement>(null)
  const [attempt, setAttempt] = useState(0)
  return (
    <div ref={page} className="h-screen bg-ground">
      <Connection key={attempt} {...props} {...useFullScreen(page)} onAgain={() => setAttempt(attempt + 1)} />
    </div>
  )
}

function Connection({ pc, showing, full, finger, whole, toggle, onLeave, onAgain }: Props & FullScreen & { onAgain: () => void }) {
  const bar = useRef<HTMLElement>(null)
  const room = useRef<HTMLDivElement>(null)
  const frame = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const field = useRef<HTMLTextAreaElement>(null)
  const beside = useRef<HTMLDivElement>(null)
  const arrow = useRef<HTMLImageElement>(null)
  const session = useRef<ReturnType<typeof open>>(null)
  const [view, tell] = useReducer(follow, beginning)
  const [quality, setQuality] = useState<Quality>('auto')
  const [sound, setSound] = useState(true)
  const [barOpen, setBarOpen] = useState(false)
  const [helperOpen, setHelperOpen] = useState(false)
  const [hint, setHint] = useState('')
  const hinted = useRef(false)
  const message = useRef<HTMLParagraphElement>(null)

  const { link, screen, displays, display, seen, failed, admin } = view
  const text = failed ?? news(link, screen, seen, pc.name)
  const ended = failed !== null || link.state === 'ended'
  const why = link.state === 'ended' ? link.why : null
  const files = useFiles({ pc: pc.name, view, tell })
  const give = (order: Order) => session.current?.send({ t: 'helper', order })
  const helper = view.helper && !ended ? { pc: pc.name, ...view.helper, there: link.state === 'connected', give } : null

  useEffect(() => {
    session.current = open(pc.id, {
      room: room.current!, frame: frame.current!, canvas: canvas.current!, field: field.current!, arrow: arrow.current!,
    }, whole, tell)
    return () => session.current?.close()
  }, [pc.id, whole])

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
  const hides = full && !finger
  const barShown = !hides || barOpen || !!text
  const inBar = () => !!bar.current?.contains(document.activeElement)
  return (
    <div
      className="relative flex h-full flex-col overflow-hidden"
      onPointerMove={event => full && !event.buttons && setBarOpen(event.clientY < (barOpen ? 60 : 2) || inBar())}
    >
      <nav
        ref={bar} aria-label="Controls" inert={!barShown}
        // A click here must not take the keyboard away from the other PC.
        onMouseDown={event => event.target instanceof HTMLSelectElement || event.preventDefault()}
        onKeyDown={event => event.key === 'Escape' && back()}
        onBlur={event => bar.current?.contains(event.relatedTarget) || setBarOpen(false)}
        className={`flex h-11 shrink-0 items-center gap-1 border-b border-line bg-card px-2 transition-transform ${hides ? 'absolute inset-x-0 top-0 z-10' : ''} ${barShown ? '' : '-translate-y-full'}`}
      >
        <Button look="text" onClick={onLeave} className="!px-2.5"><ArrowLeft aria-hidden="true" size={17} />Leave</Button>
        <p title={pc.name} className="mr-auto truncate px-2 font-medium">{pc.name}</p>
        {!ended && <>
          {displays.length > 1 && (
            <Choice
              label="Screen" value={String(display)} options={displays.map(one => [String(one.id), one.name])}
              onChange={id => session.current?.send({ t: 'display', id: Number(id) })} onDone={back}
            />
          )}
          <Choice
            label="Picture" value={quality} options={qualities}
            onChange={level => { setQuality(level); session.current?.send({ t: 'quality', level }) }} onDone={back}
          />
          {helper && (
            <Tool label="AI helper" pressed={helperOpen} onClick={() => { setHelperOpen(!helperOpen); if (helperOpen) back() }}>
              <Sparkles size={18} />
            </Tool>
          )}
          {files.can && (
            <Tool label="Send files" onClick={files.pick}>
              <FileUp size={18} />Send files
            </Tool>
          )}
          <Tool label={sound ? 'Turn sound off' : 'Turn sound on'} onClick={() => { session.current?.sound(!sound); setSound(!sound) }}>
            {sound ? <Volume2 size={18} /> : <VolumeX size={18} />}
          </Tool>
        </>}
        <Tool label={full ? 'Leave full screen' : 'Full screen'} onClick={toggle}>
          {full ? <Minimize size={18} /> : <Maximize size={18} />}
        </Tool>
      </nav>
      <div className="flex min-h-0 flex-1">
        <main
          ref={room} className="relative min-w-0 flex-1"
          onMouseDown={event => { event.preventDefault(); back() }}
        >
          <div ref={frame} className="absolute overflow-hidden">
            <canvas ref={canvas} width={0} height={0} className="h-full w-full" />
            <img ref={arrow} alt="" hidden className="pointer-events-none absolute max-w-none" />
            <textarea
              ref={field} tabIndex={text ? -1 : 0} autoComplete="off" autoCapitalize="off" autoCorrect="off" spellCheck={false}
              aria-label={`Screen of ${pc.name}. Your keys go there. Press Ctrl, Alt and Home together for the controls.`}
              onKeyDown={event => event.key === 'Tab' && onTab()}
              className="absolute inset-0 h-full w-full touch-none resize-none overflow-hidden bg-transparent text-transparent caret-transparent outline-none"
            />
          </div>
          <div role="status">
            {text && (
              <div className="absolute inset-0 grid place-items-center bg-black/60 p-6">
                <div className="w-[25rem] max-w-full rounded-card border border-line bg-card p-6 text-center shadow-2xl">
                  <Sign ended={ended} locked={!ended && link.state === 'connected' && screen === 'locked'} />
                  <p ref={message} tabIndex={-1} className="mt-3 text-balance text-base leading-relaxed outline-none">{text}</p>
                  {ended && (
                    <div className="mt-5 flex justify-center gap-2">
                      <Button onClick={onLeave}>Back</Button>
                      <Button look="main" onClick={onAgain}>Try again</Button>
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>
          <p role="status" className={`${hint && !text && !(full && barShown) ? '' : 'invisible'} pointer-events-none absolute inset-x-6 top-5 mx-auto w-fit rounded-3xl border border-line bg-card/95 px-5 py-2.5 text-center shadow-2xl`}>
            {hint}
          </p>
          <div aria-live="polite" className="pointer-events-none absolute inset-x-4 bottom-4 z-20 flex flex-col items-center gap-2 [&>*]:pointer-events-auto">
            {helper && !helperOpen && <HelperBar {...helper} onOpen={() => setHelperOpen(true)} />}
            {files.bars}
          </div>
        </main>
        <div ref={beside} className="contents">
          {helper && helperOpen && <Helper {...helper} onClose={() => { setHelperOpen(false); back() }} onDone={back} />}
        </div>
      </div>
    </div>
  )
}

function Sign({ ended, locked }: { ended: boolean; locked: boolean }) {
  const Icon = ended ? Unplug : locked ? Lock : null
  return <div className="flex h-7 items-center justify-center text-quiet">{Icon ? <Icon aria-hidden="true" size={24} /> : <Spinner />}</div>
}

type ToolProps = { label: string; pressed?: boolean; onClick: (event: MouseEvent) => void; children: ReactNode }

function Tool({ label, pressed, onClick, children }: ToolProps) {
  return (
    <Button look="text" aria-label={label} aria-pressed={pressed} title={label} onClick={onClick} className="!px-2.5 aria-pressed:bg-line aria-pressed:text-ink">
      {children}
    </Button>
  )
}

function Choice<T extends string>({ label, value, options, onChange, onDone }: {
  label: string; value: T; options: [T, string][]; onChange: (value: T) => void; onDone: () => void
}) {
  // A list that is closed without a choice says nothing. Whoever used the mouse then goes on typing to the other PC.
  const byMouse = useRef(false)
  return (
    <select
      onMouseDown={() => { byMouse.current = true }}
      onKeyDown={() => {
        if (byMouse.current) onDone()
        byMouse.current = false
      }}
      aria-label={label} title={label} value={value}
      onChange={event => {
        onChange(event.target.value as T)
        // With the arrow keys, somebody may pass a few before the right one.
        if (!event.target.matches(':focus-visible')) onDone()
      }}
      className="h-8 max-w-44 truncate rounded-lg border border-transparent bg-card px-2 text-quiet hover:bg-line hover:text-ink"
    >
      {options.map(([id, name]) => <option key={id} value={id}>{name}</option>)}
    </select>
  )
}
