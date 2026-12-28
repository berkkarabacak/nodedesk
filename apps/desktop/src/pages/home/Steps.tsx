import { Check, Copy } from 'lucide-react'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '../../components/parts'
import { WEBSITE } from '../../lib/remote'
import { PLACE, type Notice } from '../../lib/words'

/** One thing to do, in a `Group` that is a list. The buttons go below the words where there is no room beside them. */
export function Step({ n, title, text, end }: { n: number; title: string; text?: ReactNode; end?: ReactNode }) {
  return (
    <li className="flex flex-wrap items-center gap-x-4 gap-y-3 border border-transparent bg-card px-5 py-4 low:py-3">
      <span aria-hidden="true" className="grid h-8 w-8 shrink-0 place-items-center rounded-full border border-transparent bg-accent-deep font-semibold text-accent">{n}</span>
      <div className={`min-w-0 flex-1 ${text ? 'basis-48' : 'basis-16'}`}>
        <p className="text-pretty font-semibold">{title}</p>
        {text && <div className="mt-0.5 break-words text-note text-quiet">{text}</div>}
      </div>
      {end}
    </li>
  )
}

/** A step whose words name the website. Its button copies the link, to send it to the other device. */
export function LinkStep({ n, words: [title, text], look }: { n: number; words: Notice; look?: 'main' }) {
  const address = useRef<HTMLSpanElement>(null)
  // A new object for each press, so that the time begins again.
  const [copy, setCopy] = useState<{ done: boolean } | null>(null)
  useEffect(() => {
    if (!copy?.done) return
    const timer = setTimeout(() => setCopy(null), 2000)
    return () => clearTimeout(timer)
  }, [copy])

  async function onCopy() {
    try {
      await navigator.clipboard.writeText(WEBSITE)
      setCopy({ done: true })
    } catch {
      if (address.current) getSelection()?.selectAllChildren(address.current)
      setCopy({ done: false })
    }
  }

  const [before, after] = text.split(PLACE)
  const Sign = copy?.done ? Check : Copy
  return (
    <Step
      n={n} title={title}
      text={<>
        <p>{before}<span ref={address} className="cursor-text select-text text-ink">{PLACE}</span>{after}</p>
        <p role="status" className="relative">
          {copy && (copy.done ? <span className="sr-only">Copied</span> : <span className="text-warn">The link could not be copied. Press Ctrl+C to copy the address.</span>)}
        </p>
      </>}
      end={
        <Button look={look} onClick={onCopy}>
          <Sign aria-hidden="true" size={17} />
          {/* Both words have the same place, so the button keeps its width. */}
          <span className="grid text-left [&>*]:col-start-1 [&>*]:row-start-1">
            <span aria-hidden={copy?.done || undefined} className={copy?.done ? 'invisible' : ''}>Copy the link</span>
            {copy?.done && <span>Copied</span>}
          </span>
        </Button>
      }
    />
  )
}
