import { ArrowLeft, LoaderCircle, type LucideIcon } from 'lucide-react'
import { useEffect, useId, useLayoutEffect, useRef, type ComponentProps, type KeyboardEvent, type ReactNode } from 'react'
import { useAttempt } from './attempt'
import { inTabs } from './focus'

/** The sign of NodeDesk, as on the icon of the app. */
export function Mark() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" className="h-7 w-7">
      <rect width="24" height="24" rx="6" className="fill-high" />
      <path d="M7 17.5v-11l10 11v-11" fill="none" strokeWidth="2.6" className="stroke-accent" />
    </svg>
  )
}

/**
 * Windows shows the transparent borders when somebody chose a contrast theme.
 * `raised` is a question or a menu. It has the colour of a plain button, so the buttons on it are lighter.
 */
const looks = {
  main: 'border-transparent bg-accent text-accent-ink hover:bg-accent-soft active:bg-accent',
  plain: 'border-transparent bg-high text-ink hover:bg-top active:bg-high [.raised_&]:bg-top [.raised_&]:hover:bg-card',
  text: 'border-transparent text-soft hover:bg-high hover:text-ink active:bg-card [.raised_&]:hover:bg-top',
  danger: 'border-transparent bg-fail text-ground hover:bg-fail/90 active:bg-fail',
  /** It cannot be pressed now, but it can have the focus, and then says why. */
  off: 'border-line text-quiet [.raised_&]:border-top',
}

type Look = keyof typeof looks

/** The classes of a button, also for a link that looks like one. */
export const buttonLook = (look: Look, more = '') =>
  `inline-flex h-10 shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-key border px-4 font-semibold transition-colors duration-100 disabled:pointer-events-none disabled:opacity-50 [&>svg]:shrink-0 ${looks[look]} ${more}`

type ButtonProps = ComponentProps<'button'> & {
  look?: Exclude<Look, 'off'>
  /** What it began is not over. It does nothing then, but the focus stays on it. */
  busy?: boolean
  /** Why it cannot be used now. The focus can still go there, and a screen reader reads this. */
  off?: string
  /** Somebody pressed it although it is `off`, and has to see the reason. */
  onOff?: (why: string) => void
}

export function Button({ look = 'plain', busy = false, off, onOff, className = '', onClick, ...rest }: ButtonProps) {
  return (
    <button
      type="button" aria-disabled={busy || !!off || undefined} aria-description={off} title={off}
      onClick={event => {
        if (!busy && !off) return onClick?.(event)
        event.preventDefault()
        if (off) onOff?.(off)
      }}
      className={buttonLook(off ? 'off' : look, `${busy ? 'opacity-50' : ''} ${className}`)} {...rest}
    />
  )
}

/** A button with a symbol only. `label` is read out and shown when the pointer rests on it. */
export function Icon({ icon: Symbol, label, className = '', ...rest }: Omit<ButtonProps, 'children'> & { icon: LucideIcon; label: string }) {
  return (
    <Button look="text" aria-label={label} title={rest.off ?? label} className={`w-10 !px-0 ${className}`} {...rest}>
      <Symbol aria-hidden="true" size={18} />
    </Button>
  )
}

/** `ring`: that was so some time ago. `asking`: nobody knows, and it is being asked. */
export type Light = 'on' | 'warn' | 'ring' | 'asking'
/** Borders and no backgrounds, so that the dots stay in a contrast theme of Windows. */
const lights: Record<Light, string> = {
  on: 'border-4', warn: 'border-4', ring: 'border-[1.5px]', asking: 'animate-breathe border-[1.5px]',
}
const said: Record<Light, string> = { on: 'text-accent', warn: 'text-warn', ring: 'text-quiet', asking: 'text-quiet' }

/** How it is with a device, in words. The dot only repeats them. */
export function Status({ light, children }: { light?: Light; children: ReactNode }) {
  return (
    <p className={`flex gap-2 text-note ${light ? said[light] : 'text-quiet'}`}>
      {light && <span aria-hidden="true" data-light={light} className={`mt-[5px] h-2 w-2 shrink-0 rounded-full border-current ${lights[light]}`} />}
      <span className="line-clamp-2">{children}</span>
    </p>
  )
}

/** The picture of a device. `lit`: it is there. `strong`: it uses this PC now. */
export function Tile({ icon: Symbol, lit = false, small = false, strong = false }: { icon: LucideIcon; lit?: boolean; small?: boolean; strong?: boolean }) {
  const colours = strong ? 'bg-accent text-accent-ink' : lit ? 'bg-accent-deep text-accent' : 'bg-high text-soft'
  return (
    <span aria-hidden="true" className={`grid shrink-0 place-items-center ${small ? 'h-9 w-9 rounded-key' : 'h-11 w-11 rounded-tile'} ${colours}`}>
      <Symbol size={small ? 18 : 22} strokeWidth={1.8} />
    </span>
  )
}

/** Only the switch. Its words stand somewhere else on the page. */
export function Toggle({ on, onChange, className = '', ...rest }: Omit<ComponentProps<'input'>, 'onChange'> & { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <input
      type="checkbox" role="switch" checked={on} onChange={event => onChange(event.target.checked)}
      className={`relative m-0 h-6 w-11 shrink-0 appearance-none rounded-full bg-off transition-colors duration-100 before:absolute before:left-1 before:top-1 before:h-4 before:w-4 before:rounded-full before:bg-ground before:transition-transform before:duration-150 checked:bg-accent checked:before:translate-x-5 checked:before:bg-accent-ink forced-colors:w-6 forced-colors:appearance-auto forced-colors:before:hidden ${className}`}
      {...rest}
    />
  )
}

type SwitchProps = { label: string; hint?: ReactNode; on: boolean; onChange: (on: boolean) => void; inside?: boolean }

/** A row with a switch. A click anywhere on it counts. `inside`: in a group whose title has a symbol. */
export function Switch({ label, hint, on, onChange, inside = false }: SwitchProps) {
  const id = useId()
  return (
    <label className={`flex min-h-16 items-center gap-4 border border-transparent bg-card py-3 pl-5 pr-5 ${inside ? 'two:pl-14' : ''}`}>
      <span className="min-w-0 flex-1">
        <span id={id} className="block font-semibold">{label}</span>
        {hint && <span id={id + 'hint'} className="mt-0.5 block max-w-[64ch] text-pretty text-note text-quiet">{hint}</span>}
      </span>
      <Toggle on={on} onChange={onChange} aria-labelledby={id} aria-describedby={hint ? id + 'hint' : undefined} />
    </label>
  )
}

type HalvesProps<T extends string> = {
  label: string
  options: readonly (readonly [T, string])[]
  value: T
  onChange: (value: T) => void
  small?: boolean
}

/** Two or three short answers beside each other. Tab goes to the chosen one, the arrows choose another. */
export function Halves<T extends string>({ label, options, value, onChange, small = false }: HalvesProps<T>) {
  const box = useRef<HTMLDivElement>(null)
  const chosen = options.findIndex(([id]) => id === value)
  function onKey(event: KeyboardEvent) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key]
    if (!step) return
    event.preventDefault()
    event.stopPropagation()
    const next = (Math.max(chosen, 0) + step + options.length) % options.length
    onChange(options[next][0])
    ;(box.current?.children[next] as HTMLElement | undefined)?.focus()
  }
  return (
    <div
      ref={box} role="radiogroup" aria-label={label} onKeyDown={onKey}
      className="flex shrink-0 gap-0.5 [&>*:first-child]:rounded-l-key [&>*:last-child]:rounded-r-key"
    >
      {options.map(([id, name], n) => (
        <button
          key={id} type="button" role="radio" aria-checked={id === value} tabIndex={n === Math.max(chosen, 0) ? 0 : -1}
          onClick={() => id === value || onChange(id)}
          className={`h-10 flex-1 whitespace-nowrap rounded border border-transparent font-semibold transition-colors duration-100 ${small ? 'px-[11px]' : 'px-[15px]'} ${id === value ? 'bg-accent text-accent-ink' : 'bg-top text-ink hover:bg-high [.raised_&]:hover:bg-card'}`}
        >
          {name}
        </button>
      ))}
    </div>
  )
}

type DialogProps = { title: string; onClose: () => void; children: ReactNode; 'aria-describedby'?: string }

/** A window over the page. Afterwards the focus is where it was before. */
export function Dialog({ title, onClose, children, ...rest }: DialogProps) {
  const box = useRef<HTMLDialogElement>(null)
  const heading = useId()
  useLayoutEffect(() => {
    const dialog = box.current
    dialog?.showModal()
    return () => dialog?.close()
  }, [])
  return (
    <dialog
      ref={box} aria-labelledby={heading} {...rest}
      onCancel={event => { event.preventDefault(); onClose() }}
      className="raised !m-auto w-[26rem] max-w-[calc(100vw-3rem)] rounded-card border border-transparent bg-high p-5 text-ink shadow-over"
    >
      <h2 id={heading} className="break-words text-head font-semibold">{title}</h2>
      {children}
    </dialog>
  )
}

type QuestionProps = {
  title: string
  text: string
  /** The two answers, and what the second one says while it is being done. */
  no: string
  yes: string
  doing: string
  action: () => Promise<unknown>
  /** Ends the action while it is still being done, for somebody who does not want it after all. */
  stop?: () => void
  onClose: () => void
}

/** Asks before something that others will notice. */
export function Question({ title, text, no, yes, doing, action, stop, onClose }: QuestionProps) {
  const { problem, busy, attempt } = useAttempt()
  const words = useId()
  function close() {
    if (busy) stop?.()
    onClose()
  }
  return (
    <Dialog title={title} aria-describedby={words} onClose={close}>
      <div className="mt-2 grid text-pretty [&>*]:col-start-1 [&>*]:row-start-1">
        <p id={words} className={problem ? 'invisible' : 'text-soft'}>{text}</p>
        {problem && <p role="alert" className="text-fail">{problem}</p>}
      </div>
      <div className="mt-6 flex flex-wrap justify-end gap-2">
        <Button look="text" onClick={close}>{no}</Button>
        <Button look="danger" busy={busy} onClick={async () => void (await attempt(action) && onClose())}>{busy ? doing : yes}</Button>
      </div>
    </Dialog>
  )
}

export function Spinner() {
  return <LoaderCircle aria-hidden="true" size={18} className="shrink-0 animate-spin text-accent" />
}

/**
 * What a page is about. It takes the focus when it appears or changes, because
 * somebody without a mouse or without sight has to arrive there too.
 */
export function Title({ children, ...rest }: ComponentProps<'h1'> & { children: string }) {
  const title = useRef<HTMLHeadingElement>(null)
  useEffect(() => { if (!inTabs()) title.current?.focus() }, [children])
  return <h1 ref={title} tabIndex={-1} {...rest}>{children}</h1>
}

/** Everything on a page scrolls, also what only a screen reader sees. It is as wide as the window, so nothing moves aside for a scrollbar. */
export function Sheet({ header, children }: { header: ReactNode; children: ReactNode }) {
  return (
    <div className="relative h-full overflow-y-auto overflow-x-hidden">
      <div className="w-screen">
        <div className="mx-auto max-w-[864px] px-6 pb-10 wide:px-8">
          <header className="flex items-start gap-2 pb-4 pt-4 wide:pb-5 wide:pt-6 low:pb-1.5 low:pt-2">{header}</header>
          {children}
        </div>
      </div>
    </div>
  )
}

/** A page behind the main one. Escape goes back, unless it was meant for something on the page. */
export function Page({ title, onBack, children }: { title: string; onBack: () => void; children: ReactNode }) {
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('dialog[open]')) return
      // Whoever is typing or choosing from a list wants to leave only that.
      if (event.target instanceof Element && event.target.matches('input:not([type=checkbox], [type=radio]), textarea, select')) return
      onBack()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onBack])
  return (
    <Sheet header={<>
      <Icon icon={ArrowLeft} label="Back" onClick={onBack} className="-ml-2.5 -mt-0.5" />
      <Title className="min-w-0 font-display text-title font-semibold tracking-tight">{title}</Title>
    </>}>
      <main className="animate-page space-y-6">{children}</main>
    </Sheet>
  )
}

export const card = 'rounded-card border border-transparent bg-card'
export const field = 'h-10 w-full min-w-0 cursor-text select-text rounded-key border border-edge bg-low px-3 placeholder:text-quiet'
