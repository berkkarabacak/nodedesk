import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ChevronDown, Mic, Square } from 'lucide-react'

const labels = {
  idle: 'Off', starting: 'Starting…', listening: 'Listening',
  paused: 'Paused · mic on', note: 'Taking a note', error: 'Unavailable',
}
type Status = { phase: keyof typeof labels; message: string }
const idle: Status = { phase: 'idle', message: '' }
const isActive = ({ phase }: Status) => phase !== 'idle' && phase !== 'error'

function Commands() {
  return <div id="voice-commands" className="mt-4 space-y-3 border-t border-zinc-800 pt-4 text-sm leading-relaxed text-zinc-300">
    <p>With this screen focused, press <kbd className="text-zinc-100">Ctrl+Alt+F9</kbd> to start. Say “Computer help” to hear commands.
      Say “Stop listening” or press the shortcut again to release the mic.</p>
    <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
      <div>
        <dt className="font-semibold text-zinc-100">Find a window</dt>
        <dd>“Computer open browser” or “Computer list windows”, then “Computer switch one”.
          Ask “Computer where am I” to hear the current window.</dd>
      </div>
      <div>
        <dt className="font-semibold text-zinc-100">Navigate controls</dt>
        <dd>“Computer list controls”, “Computer more controls” or “Computer choose one”.
          Only supported navigation controls work. Say “Computer confirm” when prompted.</dd>
      </div>
      <div>
        <dt className="font-semibold text-zinc-100">Listen and adjust</dt>
        <dd>“Computer read selection”, “Computer time”, “Computer battery”, “Computer volume up” or “Computer play pause”.</dd>
      </div>
      <div>
        <dt className="font-semibold text-zinc-100">Dictate a note</dt>
        <dd>Say “Computer take a note”, then speak one sentence. Say “Computer save note” to save in Documents/NodeDesk Notes or “Computer cancel” to discard.</dd>
      </div>
    </dl>
    <p>“Computer pause” keeps the mic on to hear “Computer resume”. Leaving this screen or quitting NodeDesk stops voice control.</p>
    <p className="text-zinc-400">Vosk recognizes English offline. Run NodeDesk on the laptop you want to control.
      For Remote Desktop, enable your microphone in RDP and start voice control inside the remote Windows session.</p>
  </div>
}

export default function Voice() {
  const [status, setStatus] = useState<Status>(idle)
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [statusError, setStatusError] = useState('')
  const [expanded, setExpanded] = useState(false)
  const sequence = useRef(0)
  const changing = useRef(false)
  const mic = useRef(false)
  const active = isActive(status)

  const refresh = useCallback(async () => {
    if (changing.current) return
    const ticket = ++sequence.current
    try {
      const next = await invoke<Status>('voice_status') ?? idle
      if (ticket !== sequence.current) return
      mic.current = isActive(next)
      setStatusError('')
      setStatus(next)
    } catch (e) {
      // Keep Stop available until the worker confirms the microphone is off.
      if (ticket === sequence.current) setStatusError(String(e))
    }
  }, [])

  const toggle = useCallback(async () => {
    if (changing.current) return
    const ticket = ++sequence.current
    const stop = mic.current
    changing.current = true
    mic.current = true
    setPending(true)
    setError('')
    try {
      await invoke(stop ? 'voice_stop' : 'voice_start')
      if (ticket !== sequence.current) return
      mic.current = !stop
      setStatus(stop ? idle : { phase: 'starting', message: '' })
    } catch (e) {
      if (ticket !== sequence.current) return
      mic.current = stop
      setError(String(e))
    }
    changing.current = false
    setPending(false)
    void refresh()
  }, [refresh])

  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.key !== 'F9' || !event.ctrlKey || !event.altKey ||
          event.shiftKey || event.metaKey || event.repeat || event.isComposing) return
      event.preventDefault()
      void toggle()
    }
    void refresh()
    window.addEventListener('focus', refresh)
    window.addEventListener('keydown', shortcut)
    return () => {
      ++sequence.current
      window.removeEventListener('focus', refresh)
      window.removeEventListener('keydown', shortcut)
      if (mic.current) void invoke('voice_stop').catch(() => {})
    }
  }, [refresh, toggle])

  useEffect(() => {
    if (!active) return
    const timer = window.setInterval(refresh, 800)
    return () => window.clearInterval(timer)
  }, [active, refresh])

  const warning = error || statusError || (status.phase === 'error' && status.message)
  return <section aria-label="Voice control" className="mb-5 rounded-2xl border border-zinc-800 bg-zinc-900/70 p-4">
    <div className="flex flex-wrap items-center gap-3">
      <span className="rounded-xl bg-emerald-300/10 p-2 text-emerald-300"><Mic aria-hidden="true" size={21}/></span>
      <div className="mr-auto min-w-0 flex-1 basis-64">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <h2 className="font-semibold">Voice control</h2>
          <span aria-live="polite" className={'text-xs font-medium ' + (active ? 'text-emerald-300' : 'text-zinc-400')}>
            {labels[status.phase]}
          </span>
          <button type="button" aria-controls={expanded ? 'voice-commands' : undefined} aria-expanded={expanded} onClick={() => setExpanded(!expanded)}
            className="inline-flex items-center gap-1 text-xs font-medium text-emerald-300 hover:underline">
            Voice commands <ChevronDown aria-hidden="true" size={14} className={expanded ? 'rotate-180' : ''}/>
          </button>
        </div>
        <p id="voice-notice" className="mt-1 text-sm text-zinc-400">This Windows desktop only · Offline English via Vosk</p>
        <p id="voice-audio" className="text-sm text-zinc-400">Uses your default mic and speaks through your default audio output.</p>
      </div>
      <div className="flex flex-col items-center gap-1.5">
        <button type="button" aria-keyshortcuts="Control+Alt+F9" aria-describedby="voice-notice voice-audio"
          disabled={pending} onClick={toggle}
          className={'inline-flex min-w-44 items-center justify-center gap-2 rounded-xl border px-4 py-2.5 text-sm font-semibold disabled:opacity-50 ' +
            (active ? 'border-rose-400/40 bg-rose-400/10 text-rose-200 hover:bg-rose-400/20' :
              'border-emerald-300/30 bg-emerald-300/10 text-emerald-200 hover:bg-emerald-300/20')}>
          {active && <Square aria-hidden="true" fill="currentColor" size={12}/>}
          {pending ? (active ? 'Stopping…' : 'Starting…') : (active ? 'Stop voice control' : 'Start voice control')}
        </button>
        <kbd className="text-xs text-zinc-400">Ctrl+Alt+F9</kbd>
      </div>
    </div>
    {warning && <p role="alert" className="mt-3 break-words text-sm text-amber-200">{warning}</p>}
    {active && <div role="status" className="mt-3 rounded-xl bg-zinc-950/60 px-4 py-3 text-sm text-emerald-100">
      {status.message && <p className="break-words">{status.message}</p>}
      <p className="text-zinc-300">{status.phase === 'paused' ? 'The mic stays on for “Computer resume”.' :
        status.phase === 'note' ? 'Speak one sentence, then say “Computer save note” or “Computer cancel”.' :
        'Say “Computer help” for commands.'} Say “Stop listening” to release the mic.</p>
    </div>}
    {expanded && <Commands/>}
  </section>
}
