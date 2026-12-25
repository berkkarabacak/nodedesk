import { ArrowLeft, LoaderCircle } from 'lucide-react'
import { useEffect, useId, useLayoutEffect, useRef, type ComponentProps, type ReactNode } from 'react'
import { useAttempt } from './attempt'

/** The sign of NodeDesk, as on the icon of the app. */
export function Mark() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" className="h-7 w-7">
      <rect width="24" height="24" rx="6" className="fill-card" />
      <path d="M7 17.5v-11l10 11v-11" fill="none" strokeWidth="2.3" className="stroke-accent" />
    </svg>
  )
}

/** Windows shows the transparent borders when somebody chose a contrast theme. */
const looks = {
  main: 'border-transparent bg-accent font-semibold text-accent-ink hover:bg-emerald-200',
  plain: 'border-zinc-700 font-medium hover:bg-line',
  text: 'border-transparent font-medium text-quiet hover:bg-line hover:text-ink',
  danger: 'border-transparent bg-fail font-semibold text-zinc-950 hover:bg-red-200',
}

type Look = keyof typeof looks

/** The classes of a button, also for a link that looks like one. */
export const buttonLook = (look: Look, more = '') =>
  `inline-flex h-9 shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-lg border px-3.5 transition-colors disabled:pointer-events-none disabled:opacity-40 aria-disabled:opacity-40 [&>svg]:shrink-0 ${looks[look]} ${more}`

type ButtonProps = ComponentProps<'button'> & {
  look?: Look
  /** What it began is not over. It does nothing then, but the focus stays on it. */
  busy?: boolean
}

export function Button({ look = 'plain', busy = false, className = '', onClick, ...rest }: ButtonProps) {
  return (
    <button
      type="button" aria-disabled={busy || undefined}
      onClick={event => (busy ? event.preventDefault() : onClick?.(event))}
      className={buttonLook(look, className)} {...rest}
    />
  )
}

export function Switch({ label, hint, on, onChange }: { label: string; hint?: string; on: boolean; onChange: (on: boolean) => void }) {
  const id = useId()
  return (
    <label className="flex items-center gap-6 px-5 py-3.5">
      <span className="flex-1">
        <span id={id} className="block font-medium">{label}</span>
        {hint && <span id={id + 'hint'} className="mt-0.5 block text-[13px] text-quiet">{hint}</span>}
      </span>
      <input
        type="checkbox" role="switch" checked={on} onChange={event => onChange(event.target.checked)}
        aria-labelledby={id} aria-describedby={hint && id + 'hint'}
        className="relative h-6 w-11 shrink-0 appearance-none rounded-full bg-zinc-600 transition-colors before:absolute before:left-1 before:top-1 before:h-4 before:w-4 before:rounded-full before:bg-white before:transition-transform checked:bg-accent checked:before:translate-x-5 checked:before:bg-accent-ink forced-colors:w-6 forced-colors:appearance-auto forced-colors:before:hidden"
      />
    </label>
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
      className="m-auto w-[26rem] max-w-[calc(100vw-3rem)] rounded-card border border-line bg-card p-6 text-ink shadow-2xl"
    >
      <h2 id={heading} className="break-words text-lg font-semibold">{title}</h2>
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
      <div className="mt-2 grid leading-relaxed [&>*]:col-start-1 [&>*]:row-start-1">
        <p id={words} className={problem ? 'invisible' : 'text-quiet'}>{text}</p>
        {problem && <p role="alert" className="text-fail">{problem}</p>}
      </div>
      <div className="mt-6 flex flex-wrap justify-end gap-2">
        <Button onClick={close}>{no}</Button>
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
  useEffect(() => title.current?.focus(), [children])
  return <h1 ref={title} tabIndex={-1} {...rest}>{children}</h1>
}

/** Everything on a page scrolls, also what only a screen reader sees, and nothing moves aside when it begins to. */
export function Sheet({ header, children }: { header: ReactNode; children: ReactNode }) {
  return (
    <div className="relative h-screen overflow-y-auto" style={{ scrollbarGutter: 'stable both-edges' }}>
      <div className="mx-auto max-w-3xl px-4 pb-8">
        <header className="flex h-16 items-center gap-2.5">{header}</header>
        {children}
      </div>
    </div>
  )
}

/** A page behind the main one. */
export function Page({ title, onBack, children }: { title: string; onBack: () => void; children: ReactNode }) {
  return (
    <Sheet header={<>
      <Button look="text" aria-label="Back" onClick={onBack} className="-ml-2.5 !px-2.5"><ArrowLeft aria-hidden="true" size={18} /></Button>
      <Title className="text-xl font-semibold">{title}</Title>
    </>}>
      <main className="space-y-6">{children}</main>
    </Sheet>
  )
}

export const card = 'rounded-card border border-line bg-card'
export const field = 'h-10 w-full min-w-0 cursor-text select-text rounded-lg border border-zinc-700 bg-ground px-3 placeholder:text-zinc-500'
