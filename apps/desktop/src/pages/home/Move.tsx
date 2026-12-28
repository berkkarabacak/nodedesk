import { FolderOpen } from 'lucide-react'
import type { ReactNode } from 'react'
import { useAttempt } from '../../components/attempt'
import { Button } from '../../components/parts'
import { files, type Device, type PostJob, type Remote } from '../../lib/remote'
import { openFolder, RECEIVED } from '../../lib/words'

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

/**
 * Not filled yet: there are no jobs, no list and no dropping, and "Send files" does nothing.
 * Each card has `data-device` with the id of its device, for finding the one below the pointer or with the focus.
 */
export function useMove(_remote: Remote, _offline: boolean): Move {
  return { about: () => ({}), send: () => {}, problem: '', dismiss: () => {}, strip: null, list: <List />, over: null }
}

function List() {
  const { problem, busy, attempt } = useAttempt()
  return (
    <section aria-labelledby="files" className="mt-6 wide:mt-7 low:mt-3 full:!mt-0 full:rounded-card full:bg-low full:px-4 full:pb-4 full:pt-2">
      <div className="mb-1.5 flex items-center gap-1 low:mb-1">
        <h2 id="files" className="mr-auto text-head font-semibold">Sent and received</h2>
        <Button look="text" busy={busy} onClick={() => attempt(files.open)} className="-mr-[13px] !px-3 full:-mr-1 forced-colors:!mr-0">
          <FolderOpen aria-hidden="true" size={17} />{openFolder()}
        </Button>
      </div>
      <p role={problem ? 'status' : undefined} className={`full:pb-1 ${problem ? 'text-fail' : 'text-quiet'}`}>{problem || RECEIVED}</p>
    </section>
  )
}
