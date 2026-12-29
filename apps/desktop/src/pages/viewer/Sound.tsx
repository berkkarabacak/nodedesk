import { ChevronDown, Mic, Volume2 } from 'lucide-react'
import { useEffect, useId, useRef, type ReactNode } from 'react'
import { Button, Toggle } from '../../components/parts'
import type { Kind } from '../../lib/devices'
import { OLD_SOUND, sounds } from '../../lib/words'
import type { Controls } from './Bar'
import type { Place } from './useSound'

/** Moves with the sound, about as often as the screen shows a new picture. */
function Meter({ label, read }: { label: string; read: () => number }) {
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    let frame = 0
    let shown = 0
    const draw = () => {
      // It falls slowly, so that a short sound can be seen.
      shown = Math.max(read(), shown - 2)
      const bar = box.current
      if (bar) {
        bar.setAttribute('aria-valuenow', String(shown))
        ;(bar.firstElementChild as HTMLElement).style.width = `${shown}%`
      }
      frame = requestAnimationFrame(draw)
    }
    draw()
    return () => cancelAnimationFrame(frame)
  }, [read])
  return (
    <div ref={box} role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={0} className="h-2 overflow-hidden rounded-full bg-top forced-colors:border">
      <div className="h-full w-0 rounded-full bg-accent forced-colors:bg-[Highlight]" />
    </div>
  )
}

type LineProps = {
  name: string
  options: { id: string; name: string }[]
  value: string
  onChange: (id: string) => void
  read: () => number
  /** Why another one cannot be chosen now. */
  fixed?: string
}

/** One loudspeaker or microphone: which one it is, and how loud. */
function Line({ name, options, value, onChange, read, fixed }: LineProps) {
  const id = useId()
  return (
    <div className="space-y-1.5">
      <label htmlFor={id} className="block text-note text-soft">{name}</label>
      <div className="relative">
        <select
          id={id} value={value} disabled={!!fixed || options.length < 2} title={fixed} onChange={event => onChange(event.target.value)}
          className="h-9 w-full appearance-none truncate rounded-key border border-edge bg-low pl-3 pr-9 text-ink disabled:border-line"
        >
          {options.some(one => one.id === value) || <option value={value} />}
          {options.map(one => <option key={one.id} value={one.id}>{one.name}</option>)}
        </select>
        <ChevronDown aria-hidden="true" size={15} className="pointer-events-none absolute right-3 top-2.5 text-quiet" />
      </div>
      <Meter label={`${name}: level`} read={read} />
    </div>
  )
}

const Part = ({ title, children }: { title: string; children: ReactNode }) => (
  <section aria-label={title} className="space-y-3 border-t border-top px-3 pb-3 pt-3">{children}</section>
)

/** Which loudspeakers and microphones both PCs use, and whether something arrives. */
export function SoundPanel({ pc, look, onLook, sound }: Pick<Controls, 'pc' | 'look' | 'onLook' | 'sound'>) {
  const { checks, hears, there, here, chosen, choose, level, talks, talk, problem, chime, watch } = sound
  const words = sounds(pc)
  useEffect(() => {
    watch(true)
    return () => watch(false)
  }, [watch])
  // They stay the same, so that a bar does not begin anew.
  const reads = useRef<Record<string, () => number>>({})
  const levels = useRef(level)
  useEffect(() => { levels.current = level }, [level])
  const read = (place: Place, kind: Kind) => (reads.current[place + kind] ??= () => levels.current(place, kind))
  const line = (place: Place, kind: Kind, name: string, fixed?: string) => {
    const options = place === 'here' ? here[kind] : there?.[kind] ?? []
    const value = place === 'here' ? chosen[kind] : there?.[kind].find(({ used }) => used)?.id ?? ''
    return <Line name={name} options={options} value={value} onChange={id => choose(place, kind, id)} read={read(place, kind)} fixed={fixed} />
  }
  return <>
    <label className="flex min-h-10 items-center gap-3 px-3 pb-2 font-semibold">
      <Volume2 aria-hidden="true" size={17} className="shrink-0" /><span className="flex-1">{words.hear}</span>
      <Toggle on={look.sound} onChange={sound => onLook({ sound })} />
    </label>
    <Part title={words.hear}>
      {checks && line('there', 'speaker', words.speakerThere)}
      {line('here', 'speaker', 'Speakers here')}
      {checks && <div className="flex items-center gap-3">
        <Button onClick={chime} className="!h-9 !px-3">Play a test sound</Button>
        <p className="text-note text-soft">{words.test}</p>
      </div>}
    </Part>
    <Part title={words.speak}>
      <label className="flex items-center gap-3">
        <Mic aria-hidden="true" size={17} className="shrink-0" />
        <span className="flex-1 font-semibold">{words.speak}</span>
        <Toggle aria-label={words.speak} on={talks && hears} disabled={!hears} onChange={talk} className="disabled:opacity-50" />
      </label>
      {!hears && <p className="text-note text-soft">{words.deaf}</p>}
      {problem ? <p role="alert" className="text-note text-warn">{words.problems[problem]}</p> : line('here', 'microphone', 'Microphone here')}
      {checks && line('there', 'microphone', words.microphoneThere, talks && hears ? words.mine : undefined)}
      {checks && talks && hears && <p className="text-note text-soft">{words.mine}</p>}
    </Part>
    {!checks && <p className="border-t border-top px-3 py-3 text-note text-soft">{OLD_SOUND(pc)}</p>}
  </>
}
