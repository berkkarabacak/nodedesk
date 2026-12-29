import { useEffect, useState } from 'react'
import { Toggle } from '../../components/parts'
import type { Board } from '../../lib/remote'
import { apart, boards } from '../../lib/words'

export type ClipboardControls = {
  /** The name of the other PC. */
  pc: string
  /** This PC shares its clipboard. Null if that is not known. */
  shared: boolean | null
  share: (on: boolean) => void
  /** The other one does, too. */
  there: boolean
  get: () => Promise<Board | null>
  /** Another number means that something else was copied. */
  nth: number
}

function Content({ board, pc }: { board: Board; pc: string }) {
  const words = boards(pc, board.here)
  switch (board.kind) {
    case 'text':
      return <p className="max-h-60 select-text overflow-y-auto whitespace-pre-wrap break-words rounded-key bg-low p-3">{board.text}{board.more && '…'}</p>
    case 'picture':
      return board.png
        ? <img alt="The copied picture" src={`data:image/png;base64,${board.png}`} className="mx-auto max-h-60 rounded-key bg-low" />
        : <p>A picture</p>
    case 'files':
      return (
        <ul className="max-h-60 space-y-1 overflow-y-auto rounded-key bg-low p-3">
          {board.names.map((name, n) => <li key={n} className="break-words">{name}</li>)}
          {board.count > board.names.length && <li className="text-soft">and {board.count - board.names.length} more</li>}
        </ul>
      )
    default:
      return <p className="text-soft">{board.kind === 'long' ? words.long : words.kept}</p>
  }
}

/** What can be pasted on both PCs now. */
export function ClipboardPanel({ pc, shared, share, there, get, nth }: ClipboardControls) {
  const [board, setBoard] = useState<Board | null>()
  useEffect(() => {
    let over = false
    void get().then(now => { if (!over) setBoard(now) }, () => { if (!over) setBoard(null) })
    return () => { over = true }
  }, [get, nth])
  const on = shared !== false && there
  return <>
    <label className="flex min-h-10 items-center gap-3 px-3 pb-2">
      <span className="flex-1 font-semibold">Share the clipboard</span>
      <Toggle on={shared !== false} disabled={shared === null} onChange={share} />
    </label>
    <div aria-live="polite" className="space-y-2 border-t border-top p-3">
      {!there && <p className="text-soft">{apart(pc)}</p>}
      {on && board === null && <p className="text-soft">{boards(pc, true).none}</p>}
      {on && board && <>
        <p className="text-note text-soft">{boards(pc, board.here).from}</p>
        <Content board={board} pc={pc} />
      </>}
    </div>
  </>
}
