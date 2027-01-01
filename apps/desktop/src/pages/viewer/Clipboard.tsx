import { File, FileArchive, FileImage, FileMusic, Files, FileText, FileVideo, Folder, Image, Lock, Type, type LucideIcon } from 'lucide-react'
import { useEffect, useState } from 'react'
import { Toggle } from '../../components/parts'
import type { Board, BoardFile } from '../../lib/remote'
import { amount, apart, boarded, boards } from '../../lib/words'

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
  /** A browser shares text but no files or pictures. */
  textOnly?: boolean
}

const signs: Record<Board['kind'], LucideIcon> = { text: Type, picture: Image, files: Files, long: Lock, kept: Lock }
const kinds: [LucideIcon, RegExp][] = [
  [FileImage, /\.(png|jpe?g|gif|bmp|webp|heic|avif|tiff?|svg|ico)$/i],
  [FileVideo, /\.(mp4|mkv|mov|avi|webm|wmv)$/i],
  [FileMusic, /\.(mp3|wav|flac|m4a|ogg|opus|wma)$/i],
  [FileArchive, /\.(zip|7z|rar|tar|gz|iso)$/i],
  [FileText, /\.(txt|md|pdf|docx?|xlsx?|pptx?|csv|rtf|odt)$/i],
]
/** A short text has room for larger letters. */
const SHORT = 90

const source = (png: string) => `data:image/png;base64,${png}`

function One({ name, size, folder, png }: BoardFile) {
  const Sign = folder ? Folder : kinds.find(([, ends]) => ends.test(name))?.[0] ?? File
  return (
    <li className="flex items-center gap-3 rounded-key bg-low p-2">
      <span aria-hidden="true" className="grid h-11 w-14 shrink-0 place-items-center overflow-hidden rounded-part bg-card text-soft">
        {png ? <img alt="" src={source(png)} className="h-full w-full object-cover" /> : <Sign size={20} strokeWidth={1.8} />}
      </span>
      <span title={name} className="line-clamp-2 min-w-0 flex-1 break-words">{name}</span>
      {size !== null && <span className="shrink-0 pr-1 text-note text-soft">{amount(size)}</span>}
    </li>
  )
}

function Content({ board, pc }: { board: Board; pc: string }) {
  const words = boards(pc, board.here)
  switch (board.kind) {
    case 'text':
      return (
        <p className={`max-h-72 select-text overflow-y-auto whitespace-pre-wrap break-words rounded-tile bg-low p-4 ${board.letters <= SHORT ? 'text-head' : ''}`}>
          {board.text}{board.letters > [...board.text].length && '…'}
        </p>
      )
    case 'picture':
      return board.png
        ? <div className="grid place-items-center overflow-hidden rounded-tile bg-low"><img alt="The copied picture" src={source(board.png)} className="max-h-72 max-w-full" /></div>
        : <p className="text-soft">It cannot be shown here, but you can paste it.</p>
    case 'files':
      return (
        <ul className="m-0 max-h-72 list-none space-y-1 overflow-y-auto p-0">
          {board.files.map((file, n) => <One key={n} {...file} />)}
          {board.count > board.files.length && <li className="px-2 pt-1 text-soft">and {board.count - board.files.length} more</li>}
        </ul>
      )
    default:
      return <p className="text-soft">{board.kind === 'long' ? words.long : words.kept}</p>
  }
}

function Nothing({ pc, textOnly }: { pc: string; textOnly: boolean }) {
  const words = boards(pc, true)
  return (
    <div className="space-y-1 py-4 text-center">
      <div aria-hidden="true" className="flex justify-center gap-2 pb-3">
        {(textOnly ? [Type] : [Type, Image, Files]).map((Sign, n) => <span key={n} className="grid h-11 w-11 place-items-center rounded-tile bg-top text-soft"><Sign size={20} strokeWidth={1.8} /></span>)}
      </div>
      <p className="font-semibold">{words.none}</p>
      <p className="text-note text-soft">{textOnly ? 'Copy text on one PC and paste it on the other one.' : words.kinds}</p>
    </div>
  )
}

/** What can be pasted on both PCs now. */
export function ClipboardPanel({ pc, shared, share, there, get, nth, textOnly = false }: ClipboardControls) {
  const [got, setGot] = useState<{ nth: number; board: Board | null }>()
  useEffect(() => {
    let over = false
    const set = (board: Board | null) => { if (!over) setGot({ nth, board }) }
    void get().then(set, () => set(null))
    return () => { over = true }
  }, [get, nth])
  const board = got?.board
  const Sign = board && signs[board.kind]
  return <>
    <div aria-live="polite" className="p-4">
      {!there ? <p className="text-soft">{apart(pc)}</p>
        : shared === false ? <p className="text-soft">Each PC has a clipboard of its own now.</p>
        : board && Sign ? (
          // It moves when something new comes, and not when somebody only opens it again.
          <div key={got.nth} className="animate-arrive space-y-3">
            <div className="flex items-center gap-3">
              <span aria-hidden="true" className="grid h-9 w-9 shrink-0 place-items-center rounded-key bg-accent-deep text-accent"><Sign size={18} /></span>
              <div className="min-w-0">
                <p className="truncate font-semibold">{boards(pc, board.here).from}</p>
                <p className="text-note text-soft">{boarded(board)}</p>
              </div>
            </div>
            <Content board={board} pc={pc} />
          </div>
        ) : got && <Nothing pc={pc} textOnly={textOnly} />}
    </div>
    <label className="flex items-center gap-3 border-t border-top px-4 py-3">
      <span className="flex-1">Share the clipboard</span>
      <Toggle on={shared !== false} disabled={shared === null} onChange={share} />
    </label>
  </>
}
