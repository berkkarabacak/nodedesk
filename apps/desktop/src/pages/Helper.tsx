import { Sparkles, X } from 'lucide-react'
import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from 'react'
import { Button, Icon, Spinner } from '../components/parts'
import { Strip } from '../components/Strip'
import type { HelperLine, HelperState, Order } from '../lib/remote'
import { asks, helping } from '../lib/words'

const looks: Record<HelperLine['who'], string> = {
  person: 'ml-auto w-fit max-w-[85%] rounded-tile bg-high px-3 py-2',
  helper: '',
  step: 'text-note text-quiet',
  problem: 'text-warn',
}

type Props = {
  pc: string
  state: HelperState
  lines: HelperLine[]
  /** The connection works, so that orders arrive. */
  there: boolean
  give: (order: Order) => void
}

/** Next to the picture: what the person wants from the AI on the other PC, and what it does. */
export function Helper({ pc, state, lines, there, give, onClose, onDone }: Props & { onClose: () => void; onDone: () => void }) {
  const [text, setText] = useState('')
  const list = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight
  }, [lines, state])

  const say = (text: string) => give({ k: 'say', text })
  function send(event: FormEvent | KeyboardEvent) {
    event.preventDefault()
    if (!there || !text.trim()) return
    say(text)
    setText('')
  }
  function onKey(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) send(event)
  }

  return (
    <aside
      aria-label="AI helper" onKeyDown={event => event.key === 'Escape' && onDone()}
      className="flex w-80 shrink-0 flex-col border-l border-line bg-low"
    >
      <div className="flex items-center gap-2 py-1 pl-4 pr-1.5">
        <h2 className="mr-auto text-head font-semibold">AI helper</h2>
        <Icon icon={X} label="Close" onClick={onClose} />
      </div>
      <div ref={list} role="log" tabIndex={0} className="min-h-0 flex-1 space-y-2.5 overflow-y-auto px-4 py-2 focus-visible:-outline-offset-2">
        {lines.map(({ who, text }, n) => (
          <p key={n} className={`cursor-text select-text whitespace-pre-wrap break-words ${looks[who] ?? looks.helper}`}>{text}</p>
        ))}
        {(state === 'off' || !lines.length) && (
          <p className="text-pretty text-soft">{helping(state === 'off' ? state : 'ready', pc)}</p>
        )}
      </div>
      {state !== 'off' && (
        <form onSubmit={send} className="space-y-2.5 border-t border-line p-3 low:space-y-2 low:p-2">
          {(state === 'working' || state === 'paused') && (
            <div className="flex items-center gap-2">
              {state === 'working' && <Spinner />}
              <p role="status" className="mr-auto min-w-0 text-soft">{helping(state, pc)}</p>
              {state === 'paused' && <Button disabled={!there} onClick={() => give({ k: 'go' })}>Continue</Button>}
              <Button look="danger" disabled={!there} onClick={() => give({ k: 'stop' })}>Stop</Button>
            </div>
          )}
          {state === 'ready' && asks(lines) && (
            <div className="flex gap-2">
              <Button disabled={!there} onClick={() => say('Yes')}>Yes</Button>
              <Button disabled={!there} onClick={() => say('No')}>No</Button>
            </div>
          )}
          <textarea
            autoFocus rows={3} maxLength={4000} value={text} onChange={event => setText(event.target.value)} onKeyDown={onKey}
            aria-label="What the helper should do" placeholder="For example: Open the newest file in Downloads"
            className="block w-full cursor-text select-text resize-none rounded-key border border-edge bg-ground px-3 py-2 placeholder:text-quiet"
          />
          <Button look="main" type="submit" disabled={!there || !text.trim()} className="w-full">Send</Button>
        </form>
      )}
    </aside>
  )
}

/** Whoever has closed the rest must still see that it works, and be able to stop it. */
export function HelperBar({ pc, state, lines, there, give, onOpen }: Props & { onOpen: () => void }) {
  if (state !== 'working' && state !== 'paused') return null
  const last = lines[lines.length - 1]
  return (
    <Strip
      over sign={Sparkles} words={['AI helper', state === 'working' && last?.who === 'step' ? last.text : helping(state, pc)]}
      end={<>
        <Button look="text" onClick={onOpen}>Show</Button>
        <Button look="danger" disabled={!there} onClick={() => give({ k: 'stop' })}>Stop</Button>
      </>}
    />
  )
}
