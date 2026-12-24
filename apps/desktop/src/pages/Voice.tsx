import { invoke } from '@tauri-apps/api/core'
import { Mic, Square } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { Button, card, Page } from '../components/parts'
import { sentence } from '../lib/remote'

const labels = {
  idle: 'Off', starting: 'Starting…', listening: 'Listening',
  paused: 'Paused, microphone on', note: 'Taking a note', error: 'Not available',
}
type Status = { phase: keyof typeof labels; message: string }
const idle: Status = { phase: 'idle', message: '' }
const isActive = ({ phase }: Status) => phase !== 'idle' && phase !== 'error'

const next = {
  paused: 'The microphone stays on to hear “Computer resume”.',
  note: 'Speak one sentence, then say “Computer save note” or “Computer cancel”.',
}

const commands = [
  ['Find a window', '“Computer open browser” or “Computer list windows”, then “Computer switch one”. “Computer where am I” says which window is in front.'],
  ['Move around in it', '“Computer list controls”, “Computer more controls” or “Computer choose one”. Say “Computer confirm” when you are asked.'],
  ['Listen and adjust', '“Computer read selection”, “Computer time”, “Computer battery”, “Computer volume up” or “Computer play pause”.'],
  ['Dictate a note', '“Computer take a note”, then one sentence. “Computer save note” puts it into Documents/NodeDesk Notes, “Computer cancel” throws it away.'],
  ['Pause and stop', '“Computer pause” and “Computer resume”. “Stop listening” turns the microphone off.'],
]

export default function Voice({ onBack }: { onBack: () => void }) {
  const [status, setStatus] = useState<Status>(idle)
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const sequence = useRef(0)
  const changing = useRef(false)
  const mic = useRef(false)
  const active = isActive(status)

  const refresh = useCallback(async () => {
    if (changing.current) return
    const ticket = ++sequence.current
    try {
      const now = await invoke<Status>('voice_status')
      if (ticket !== sequence.current) return
      mic.current = isActive(now)
      setStatus(now)
    } catch (problem) {
      // The Stop button stays until it is certain that the microphone is off.
      if (ticket === sequence.current) setError(sentence(problem))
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
    } catch (problem) {
      if (ticket !== sequence.current) return
      mic.current = stop
      setError(sentence(problem))
    }
    changing.current = false
    setPending(false)
    void refresh()
  }, [refresh])

  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if (event.key !== 'F9' || !event.ctrlKey || !event.altKey || event.shiftKey || event.metaKey || event.repeat) return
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

  const warning = error || (status.phase === 'error' && status.message)
  return (
    <Page title="Voice control" onBack={onBack}>
      <section aria-label="Microphone" className={`${card} p-6`}>
        <div className="flex items-center gap-4">
          <Mic aria-hidden="true" size={22} className={active ? 'text-accent' : 'text-quiet'} />
          <p aria-live="polite" className="mr-auto text-base font-semibold">{labels[status.phase]}</p>
          <kbd className="text-[13px] text-quiet" style={{ fontFamily: 'inherit' }}>Ctrl+Alt+F9</kbd>
          <Button
            look={active ? 'plain' : 'main'} disabled={pending} onClick={toggle}
            aria-keyshortcuts="Control+Alt+F9" aria-describedby="voice-notice" className="min-w-44"
          >
            {active && <Square aria-hidden="true" fill="currentColor" size={11} />}
            {pending ? (active ? 'Stopping…' : 'Starting…') : (active ? 'Stop voice control' : 'Start voice control')}
          </Button>
        </div>
        {active && (
          <div role="status" className="mt-4 rounded-xl bg-ground px-4 py-3">
            {status.message && <p className="break-words">{status.message}</p>}
            <p className="text-quiet">
              {next[status.phase as keyof typeof next] ?? 'Say “Computer help” to hear the commands.'} Say “Stop listening” to turn the microphone off.
            </p>
          </div>
        )}
        {warning && <p role="alert" className="mt-4 break-words text-warn">{warning}</p>}
        <p id="voice-notice" className="mt-4 leading-relaxed text-quiet">
          It understands English and works without the internet. It uses the default microphone of this PC and answers
          through its speakers. It stops when you leave this page.
        </p>
      </section>
      <section aria-labelledby="commands">
        <h2 id="commands" className="mb-2 px-1 font-semibold text-quiet">What you can say</h2>
        <dl className={`${card} divide-y divide-line`}>
          {commands.map(([what, how]) => (
            <div key={what} className="grid grid-cols-[10rem_1fr] gap-4 px-5 py-3.5">
              <dt className="font-medium">{what}</dt>
              <dd className="leading-relaxed text-quiet">{how}</dd>
            </div>
          ))}
        </dl>
      </section>
    </Page>
  )
}
