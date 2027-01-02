import { Check, type LucideIcon } from 'lucide-react'
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode, type RefObject } from 'react'

/** So far it stays away from the edge of the window. */
const EDGE = 8

/** Where it opens: at the pointer, or below a button with the same left or right edge. */
type Spot = ({ left: number } | { right: number }) & { top: number; above?: number }

type PopupProps = {
  label: string
  at: Spot
  /** The button that opened it. A press there does not count as beside it, because that button closes it by itself. */
  from: RefObject<HTMLElement | null>
  role?: 'dialog' | 'menu'
  onClose: () => void
  onKeyDown?: (event: KeyboardEvent) => void
  className?: string
  children: ReactNode
}

/**
 * Lies over the page until somebody presses Escape or something beside it. Afterwards the focus is where it was.
 * It stays in its place in the document, because in full screen only what is inside the page can be seen.
 */
export function Popup({ label, at, from, role = 'dialog', onClose, onKeyDown, className = '', children }: PopupProps) {
  const box = useRef<HTMLDivElement>(null)
  /** The focus goes back by itself. While developing, React does that once right after the start. */
  const returning = useRef(false)
  const ours = useCallback((target: EventTarget | null) =>
    target instanceof Node && !!(box.current?.contains(target) || from.current?.contains(target)), [from])

  useLayoutEffect(() => {
    const popup = box.current!
    const { width, height } = popup.getBoundingClientRect()
    const left = 'left' in at ? at.left : at.right - width
    const low = innerHeight - EDGE - height
    const top = at.top <= low ? at.top : at.above === undefined ? low : at.above - height
    popup.style.left = `${Math.max(EDGE, Math.min(left, innerWidth - EDGE - width))}px`
    popup.style.top = `${Math.max(EDGE, top)}px`
  }, [at])

  useLayoutEffect(() => {
    const popup = box.current!
    const before = document.activeElement
    popup.querySelector<HTMLElement>('button:not([tabindex="-1"]), input')?.focus({ preventScroll: true })
    return () => {
      // Whoever pressed something else has the focus there already.
      const lost = popup.contains(document.activeElement) || document.activeElement === document.body
      returning.current = true
      if (lost && before instanceof HTMLElement) before.focus({ preventScroll: true })
      returning.current = false
    }
  }, [])

  useEffect(() => {
    const outside = (event: Event) => { if (!ours(event.target)) onClose() }
    // It would stay behind while its button moves away.
    window.addEventListener('scroll', outside, true)
    window.addEventListener('pointerdown', outside, true)
    window.addEventListener('resize', onClose)
    window.addEventListener('blur', onClose)
    return () => {
      window.removeEventListener('scroll', outside, true)
      window.removeEventListener('pointerdown', outside, true)
      window.removeEventListener('resize', onClose)
      window.removeEventListener('blur', onClose)
    }
  }, [onClose, ours])

  return (
    <div
      ref={box} role={role} aria-label={label}
      // What is below must not hear of it: Escape there goes back, and an arrow goes to another device.
      onKeyDown={event => {
        event.stopPropagation()
        if (event.key !== 'Escape') return onKeyDown?.(event)
        event.preventDefault()
        onClose()
      }}
      onClick={event => event.stopPropagation()}
      onContextMenu={event => { event.preventDefault(); event.stopPropagation() }}
      onBlur={event => event.relatedTarget && !returning.current && !ours(event.relatedTarget) && onClose()}
      className={`raised fixed z-20 max-h-[calc(100vh-16px)] max-w-[calc(100vw-16px)] animate-menu overflow-y-auto rounded-tile bg-high p-1.5 text-ink shadow-over ${className}`}
    >
      {children}
    </div>
  )
}

/** `chosen`: whether this is the one of several that counts now. */
export type Item = {
  icon?: LucideIcon
  label: string
  bad?: boolean
  chosen?: boolean
  /** Why it cannot be done now. It can be pressed all the same, and `onSelect` has to say so. */
  off?: string
  onSelect: () => void
}

export function Items({ items, onClose }: { items: Item[]; onClose: () => void }) {
  return items.map(({ icon: Symbol = Check, label, bad, chosen, off, onSelect }, n) => (
    <button
      key={n} type="button" role={chosen === undefined ? 'menuitem' : 'menuitemradio'} aria-checked={chosen} aria-disabled={!!off || undefined} aria-description={off} title={off}
      // The menu opens with the focus on what counts now.
      tabIndex={chosen === false ? -1 : undefined}
      // First closed, so that a question that comes now gives the focus back to the button and not to this.
      onClick={() => { onClose(); onSelect() }}
      className={`flex h-10 w-full items-center gap-3 rounded-key px-3 text-left hover:bg-top focus-visible:bg-top focus-visible:-outline-offset-2 ${bad ? 'text-fail' : off ? 'text-quiet' : ''}`}
    >
      <Symbol aria-hidden="true" size={17} className={`shrink-0 ${chosen === false ? 'invisible' : ''}`} /><span title={label} className="truncate">{label}</span>
    </button>
  ))
}

/** The arrows go from line to line, and from the last one to the first. */
export function walk(event: KeyboardEvent) {
  const lines = [...event.currentTarget.querySelectorAll<HTMLElement>('[role^="menuitem"]')]
  const here = lines.indexOf(document.activeElement as HTMLElement)
  const next = {
    ArrowDown: (here + 1) % lines.length, ArrowUp: (Math.max(here, 0) + lines.length - 1) % lines.length, Home: 0, End: lines.length - 1,
  }[event.key]
  if (next === undefined) return
  event.preventDefault()
  lines[next]?.focus()
}

/** Opens something below a button, or at the pointer after a right-click. `popup` goes into a `Popup`. */
export function usePopup(role: 'dialog' | 'menu', edge: 'left' | 'right' = 'right') {
  const [at, setAt] = useState<Spot | null>(null)
  const button = useRef<HTMLButtonElement>(null)
  const onClose = useCallback(() => setAt(null), [])
  function below() {
    const place = button.current?.getBoundingClientRect()
    if (!place) return
    const { left, right, top, bottom } = place
    setAt({ ...(edge === 'left' ? { left } : { right }), top: bottom + 4, above: top - 4 })
  }
  return {
    popup: at && { at, from: button, onClose },
    /** For the button. */
    opener: {
      ref: button, 'aria-haspopup': role, 'aria-expanded': !!at,
      onClick: () => (at ? onClose() : below()),
    } as const,
    /** For everything that a right-click counts on. The menu key and Shift+F10 come here too, without a pointer. */
    onContextMenu: (event: MouseEvent) => {
      event.preventDefault()
      if (event.button === 2) setAt({ left: event.clientX, top: event.clientY })
      else below()
    },
  }
}

/** The menu of one thing: `opener` for its "..." button, `onContextMenu` for the whole, and `menu` somewhere inside. */
export function useMenu(label: string, items: Item[], wide = 'w-52') {
  const { popup, opener, onContextMenu } = usePopup('menu')
  const menu = popup && (
    <Popup {...popup} label={label} role="menu" className={wide} onKeyDown={event => (event.key === 'Tab' ? popup.onClose() : walk(event))}>
      <Items items={items} onClose={popup.onClose} />
    </Popup>
  )
  return { menu, opener, onContextMenu }
}
