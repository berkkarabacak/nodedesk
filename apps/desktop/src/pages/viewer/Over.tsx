import { FileUp, Lock, Unplug } from 'lucide-react'
import type { ReactNode, RefObject } from 'react'
import { useFocusKept } from '../../components/focus'
import { Button, Spinner } from '../../components/parts'
import { letGo } from '../../lib/words'

type CoverProps = {
  text: string
  ended: boolean
  locked: boolean
  message: RefObject<HTMLParagraphElement | null>
  onLeave: () => void
  onAgain: () => void
}

/** A sentence in the middle, while there is no picture or no use for it. */
export function Cover({ text, ended, locked, message, onLeave, onAgain }: CoverProps) {
  const Sign = ended ? Unplug : Lock
  return (
    // In a low window it goes up for the lines about files, and if there is still no room, it lies over them.
    <div className="pointer-events-none absolute inset-0 z-20 grid place-items-center overflow-y-auto p-6 low:[main:has(li)_&]:items-start low:[main:has(li)_&]:py-3">
      <div className="pointer-events-auto w-[25rem] max-w-full rounded-card border border-transparent bg-card p-6 text-center shadow-over">
        <div className="flex h-[26px] items-center justify-center text-soft">{ended || locked ? <Sign aria-hidden="true" size={26} /> : <Spinner />}</div>
        <p ref={message} tabIndex={-1} data-rest={ended || undefined} className="mt-4 text-balance text-head outline-none">{text}</p>
        {ended && (
          <div className="mt-6 flex justify-center gap-2">
            <Button onClick={onLeave}>Close</Button>
            <Button look="main" onClick={onAgain}>Try again</Button>
          </div>
        )}
      </div>
    </div>
  )
}

/** Files are held over the picture. */
export const Dropping = ({ pc }: { pc: string }) => (
  <div className="pointer-events-none absolute inset-3 z-20 grid place-items-center rounded-card border-2 border-dashed border-accent bg-black/60 p-3">
    <p role="status" className="flex max-w-full items-center gap-3 rounded-full border border-transparent bg-accent px-6 py-3 text-head font-semibold text-accent-ink">
      <FileUp aria-hidden="true" size={20} className="shrink-0" /><span className="min-w-0 break-words">{letGo(pc)}</span>
    </p>
  </div>
)

/** A sentence at the top that goes away by itself. It is there before it says something, otherwise it might not be read out. */
export const Hint = ({ shown, children }: { shown: boolean; children: string }) => (
  <p role="status" className={`${shown ? '' : 'invisible'} pointer-events-none absolute inset-x-6 top-6 z-10 mx-auto w-fit max-w-3xl text-pretty rounded-[22px] border border-transparent bg-card/95 px-5 py-2.5 text-center shadow-over`}>
    {children}
  </p>
)

/** Lines over the lower part of the picture. `files` has its own words for those who listen. */
export function Lines({ first, files, last }: { first: ReactNode; files: ReactNode; last: ReactNode }) {
  const kept = useFocusKept()
  const list = 'm-0 grid list-none grid-cols-1 justify-items-center p-0'
  return (
    <div
      {...kept}
      // A click here must not take the keyboard away from the other PC.
      onMouseDown={event => event.preventDefault()}
      className="pointer-events-none absolute inset-x-0 bottom-0 z-20 max-h-full overflow-y-auto px-4 pb-6 low:pb-4 [&_li]:pointer-events-auto"
    >
      <ul aria-live="polite" className={list}>{first}</ul>
      {files}
      <ul aria-live="polite" className={list}>{last}</ul>
    </div>
  )
}
