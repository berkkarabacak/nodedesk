import { ArrowLeft, ChevronDown, FileUp, Maximize, Minimize, Monitor, Sparkles, Volume2, VolumeX } from 'lucide-react'
import { useSyncExternalStore, type ComponentProps, type MouseEvent, type ReactNode } from 'react'
import { useMenu } from '../../components/Menu'
import { Button, Icon } from '../../components/parts'
import type { View as Look } from '../../lib/choices'
import type { Display } from '../../lib/remote'
import { EXIT, PICTURES } from '../../lib/words'
import { More } from './More'

/** What somebody can do with the picture of another PC. */
export type Controls = {
  displays: Display[]
  display: number
  onDisplay: (id: number) => void
  look: Look
  onLook: (change: Partial<Look>) => void
  /** Null if that PC has none. */
  helper: { open: boolean; toggle: () => void } | null
  /** Null if that PC does not know what to do with files. */
  onSend: (() => void) | null
}

type Props = Omit<ComponentProps<'nav'>, 'children'> & {
  pc: string
  /** Null while there is nothing to control. The ways out stay. */
  controls: Controls | null
  full: boolean
  /** It lies over the picture and comes only when somebody wants it. */
  floats: boolean
  shown: boolean
  onLeave: () => void
  onFull: (event: MouseEvent) => void
}

/** From this width on, everything has room in the bar. The same as `wide` in tailwind.config.js. */
const WIDE = '(min-width: 1008px)'

function useWide(): boolean {
  return useSyncExternalStore(tell => {
    const query = window.matchMedia?.(WIDE)
    query?.addEventListener('change', tell)
    return () => query?.removeEventListener('change', tell)
  }, () => window.matchMedia?.(WIDE).matches ?? true)
}

const tool = '!px-3'

// Nothing here may have a lasting `transform`: the menus count their place from the window.
const lies = 'absolute inset-x-0 top-0 z-30 mx-auto h-14 w-fit max-w-full rounded-b-card bg-card px-3 shadow-over transition-[transform,visibility] duration-150'
const stands = 'relative z-30 h-12 border-b border-line bg-low px-2'

/** The controls above the picture of another PC. */
export function Bar({ pc, controls, full, floats, shown, onLeave, onFull, ...rest }: Props) {
  const wide = useWide()
  const sound = controls?.look.sound
  return (
    <nav
      aria-label="Controls" inert={!shown}
      // A click here must not take the keyboard away from the other PC.
      onMouseDown={event => event.preventDefault()}
      className={`peer flex shrink-0 items-center gap-1 ${floats ? lies : stands} ${shown ? '' : 'invisible -translate-y-full'}`} {...rest}
    >
      <Button look="text" onClick={onLeave} className={tool}><ArrowLeft aria-hidden="true" size={18} />Leave</Button>
      <p title={pc} className={`min-w-0 truncate px-2 font-semibold ${floats ? 'mr-4 max-w-80' : 'mr-auto'}`}>{pc}</p>
      {controls && wide && <>
        {controls.displays.length > 1 && (
          <Choice
            label="Screen" value={controls.display} options={controls.displays.map(({ id, name }) => [id, name] as const)} onChange={controls.onDisplay}
          >
            {name => <><Monitor aria-hidden="true" size={17} /><span className="max-w-44 truncate">{name}</span></>}
          </Choice>
        )}
        <Choice label="Picture" value={controls.look.quality} options={PICTURES} onChange={quality => controls.onLook({ quality })}>{() => 'Picture'}</Choice>
        <span aria-hidden="true" className="mx-1 h-6 w-px shrink-0 bg-top" />
      </>}
      {controls?.onSend && <Button onClick={controls.onSend} className={`${tool} !h-9`}><FileUp aria-hidden="true" size={17} />Send files</Button>}
      {controls && wide && <>
        <Button look="text" title={sound ? 'Turn sound off' : 'Turn sound on'} onClick={() => controls.onLook({ sound: !sound })} className={tool}>
          {sound ? <Volume2 aria-hidden="true" size={18} /> : <VolumeX aria-hidden="true" size={18} />}{sound ? 'Sound' : 'Sound off'}
        </Button>
        {controls.helper && (
          <Button look="text" aria-pressed={controls.helper.open} onClick={controls.helper.toggle} className={`${tool} aria-pressed:bg-high aria-pressed:text-ink`}>
            <Sparkles aria-hidden="true" size={17} />AI helper
          </Button>
        )}
      </>}
      {wide
        ? <Button look="text" onClick={onFull} className={tool}>{full ? <Minimize aria-hidden="true" size={17} /> : <Maximize aria-hidden="true" size={17} />}{full ? EXIT : 'Full screen'}</Button>
        : <Icon icon={full ? Minimize : Maximize} label={full ? EXIT : 'Full screen'} onClick={onFull} />}
      {controls && !wide && <More {...controls} />}
    </nav>
  )
}

type ChoiceProps<T> = {
  label: string
  value: T
  options: readonly (readonly [T, string])[]
  onChange: (value: T) => void
  /** What stands on the button. */
  children: (chosen: string) => ReactNode
}

/** A button that opens a list with one chosen line. */
function Choice<T extends string | number>({ label, value, options, onChange, children }: ChoiceProps<T>) {
  const chosen = options.find(([id]) => id === value)?.[1] ?? ''
  const { menu, opener } = useMenu(label, options.map(([id, name]) => ({ label: name, chosen: id === value, onSelect: () => onChange(id) })))
  return <>
    <Button look="text" aria-label={`${label}: ${chosen}`} title={`${label}: ${chosen}`} {...opener} className={`${tool} aria-expanded:bg-high aria-expanded:text-ink`}>
      {children(chosen)}<ChevronDown aria-hidden="true" size={15} className="text-quiet" />
    </Button>
    {menu}
  </>
}
