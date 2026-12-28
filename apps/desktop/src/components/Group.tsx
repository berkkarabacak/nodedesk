import { ChevronDown, ChevronRight, type LucideIcon } from 'lucide-react'
import { useState, type ReactNode } from 'react'

/** Rows that belong together: large corners outside, small ones where two rows meet. As on the phone. */
export function Group({ children, list = false }: { children: ReactNode; list?: boolean }) {
  const Part = list ? 'ul' : 'div'
  return <Part className="m-0 list-none space-y-0.5 p-0 [&>*:first-child]:rounded-t-card [&>*:last-child]:rounded-b-card [&>*]:rounded-part">{children}</Part>
}

type RowProps = { title: string; text?: ReactNode; end?: ReactNode; icon?: LucideIcon; inside?: boolean }

/** One row of a group. `inside`: in a group whose title has a symbol. A row with a switch is `Switch`. */
export function Row({ title, text, end, icon: Symbol, inside = false }: RowProps) {
  return (
    <div className={`flex min-h-16 flex-wrap items-center justify-end gap-x-4 gap-y-2 border border-transparent bg-card py-3 pl-5 pr-5 ${inside ? 'two:pl-14' : ''}`}>
      {Symbol && <Symbol aria-hidden="true" size={20} strokeWidth={1.8} className="shrink-0 text-soft" />}
      {/* With very large letters there is no room for both, and `end` goes below. */}
      <div className="min-w-0 flex-1 basis-32">
        <p className="break-words font-semibold">{title}</p>
        {text && <p className="mt-0.5 max-w-[64ch] text-pretty text-note text-quiet">{text}</p>}
      </div>
      {end}
    </div>
  )
}

type FoldProps = { icon: LucideIcon; title: string; text: string; start?: boolean; children: ReactNode }

/** A group that opens. Closed, it says in one line how things are. Open, its rows say it. `start`: open at first. */
export function Fold({ icon: Symbol, title, text, start = false, children }: FoldProps) {
  const [open, setOpen] = useState(start)
  return (
    <section aria-label={title}>
      <Group>
        <button
          type="button" aria-expanded={open} onClick={() => setOpen(!open)}
          className={`flex w-full items-center gap-4 border border-transparent bg-card px-5 text-left transition-colors duration-100 hover:bg-high ${open ? 'min-h-12 py-2' : 'min-h-16 py-3'}`}
        >
          <Symbol aria-hidden="true" size={20} strokeWidth={1.8} className="shrink-0 text-soft" />
          <span className="min-w-0 flex-1">
            <span className="block font-semibold">{title}</span>
            {!open && <span title={text} className="mt-0.5 block truncate text-note text-quiet">{text}</span>}
          </span>
          <ChevronDown aria-hidden="true" size={18} className={`shrink-0 text-quiet ${open ? 'rotate-180' : ''}`} />
        </button>
        {open && children}
      </Group>
    </section>
  )
}

type WayProps = { icon?: LucideIcon; title: string; text?: string; inside?: boolean; onClick: () => void }

/** A row that leads to a page of its own. Its arrow points to the side, that of a group points down. */
export function Way({ icon: Symbol, title, text, inside = false, onClick }: WayProps) {
  return (
    <button
      type="button" onClick={onClick}
      className={`flex min-h-16 w-full items-center gap-4 border border-transparent bg-card py-3 pl-5 pr-5 text-left transition-colors duration-100 hover:bg-high ${inside ? 'two:pl-14' : ''}`}
    >
      {Symbol && <Symbol aria-hidden="true" size={20} strokeWidth={1.8} className="shrink-0 text-soft" />}
      <span className="min-w-0 flex-1">
        <span className="block font-semibold">{title}</span>
        {text && <span className="mt-0.5 block text-pretty text-note text-quiet">{text}</span>}
      </span>
      <ChevronRight aria-hidden="true" size={18} className="shrink-0 text-quiet" />
    </button>
  )
}
