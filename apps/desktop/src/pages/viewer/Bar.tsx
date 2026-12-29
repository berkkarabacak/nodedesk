import { ChevronDown, Clipboard, FileUp, Maximize, Mic, Minimize, Monitor, SignalLow, Sparkles, Volume2, VolumeX } from 'lucide-react'
import { useSyncExternalStore, type ComponentProps, type MouseEvent, type ReactNode } from 'react'
import { Popup, useMenu, usePopup } from '../../components/Menu'
import { Button, Icon } from '../../components/parts'
import type { View as Look } from '../../lib/choices'
import type { Display } from '../../lib/remote'
import type { Speed } from '../../lib/speed'
import { EXIT, SPEEDS } from '../../lib/words'
import type { Zoom } from '../../lib/zoom'
import { ClipboardPanel, type ClipboardControls } from './Clipboard'
import { More } from './More'
import { SoundPanel } from './Sound'
import type { SoundControls } from './useSound'

/** What somebody can do with the picture of another PC. */
export type Controls = {
  /** Its name. */
  pc: string
  displays: Display[]
  display: number
  onDisplay: (id: number) => void
  look: Look
  onLook: (change: Partial<Look>) => void
  sound: SoundControls
  clipboard: ClipboardControls
  /** The other PC can turn its loudspeakers off. */
  silences: boolean
  /** Null if the other PC cannot make its screens black. */
  dark: { on: boolean; turn: (on: boolean) => void } | null
  zoom: Zoom
  onZoom: (zoom: Zoom) => void
  /** Presses these keys together on the other PC. */
  onKeys: (keys: readonly number[]) => void
  /** Saves what is seen now. */
  onPicture: () => void
  speed: Speed
  /** Null if that PC has none. */
  helper: { open: boolean; toggle: () => void } | null
  /** Null if that PC does not know what to do with files. */
  onSend: (() => void) | null
}

type Props = Omit<ComponentProps<'nav'>, 'children'> & {
  /** The list of all PCs that are open. It is the way out, too. */
  tabs: ReactNode
  /** Null while there is nothing to control. */
  controls: Controls | null
  full: boolean
  /** It lies over the picture and comes only when somebody wants it. */
  floats: boolean
  shown: boolean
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
const lies = 'absolute inset-x-0 top-0 z-30 mx-auto h-14 w-fit max-w-full rounded-b-card bg-card px-3 shadow-over transition-[transform,visibility] duration-150 [[inert]_&]:transition-none'
export const stands = 'relative z-30 h-12 border-b border-line bg-low px-2'

/** The tabs, and beside them the controls for the PC in front. */
export function Bar({ tabs, controls, full, floats, shown, onFull, ...rest }: Props) {
  const wide = useWide()
  return (
    <nav
      aria-label="Controls" inert={!shown}
      // A click here must not take the keyboard away from the other PC.
      onMouseDown={event => event.preventDefault()}
      className={`peer flex shrink-0 items-center gap-1 ${floats ? lies : stands} ${shown ? '' : 'invisible -translate-y-full'}`} {...rest}
    >
      {tabs}
      <Slow speed={controls?.speed ?? 'good'} short={!wide} />
      {controls && wide && <>
        {controls.displays.length > 1 && (
          <Choice
            label="Screen" value={controls.display} options={controls.displays.map(({ id, name }) => [id, name] as const)} onChange={controls.onDisplay}
          >
            {name => <><Monitor aria-hidden="true" size={17} /><span className="max-w-44 truncate">{name}</span></>}
          </Choice>
        )}
        <span aria-hidden="true" className="mx-1 h-6 w-px shrink-0 bg-top" />
      </>}
      {controls?.onSend && (
        <Button onClick={controls.onSend} aria-label="Send files" title="Send files" className={`${tool} !h-9`}>
          <FileUp aria-hidden="true" size={17} /><span className="max-two:hidden">Send files</span>
        </Button>
      )}
      {controls?.sound.talks && controls.sound.hears && (
        <Button look="text" aria-label="Microphone on" title="Turn your microphone off" onClick={() => controls.sound.talk(false)} className={`${tool} !text-accent`}>
          <Mic aria-hidden="true" size={17} /><span className="max-full:hidden">Microphone on</span>
        </Button>
      )}
      {controls && wide && <>
        <Panel label="Sound" button={<>
          {controls.look.sound ? <Volume2 aria-hidden="true" size={18} /> : <VolumeX aria-hidden="true" size={18} />}{controls.look.sound ? 'Sound' : 'Sound off'}
        </>}>
          <SoundPanel {...controls} />
        </Panel>
        <Panel label="Clipboard" named button={<><Clipboard aria-hidden="true" size={17} /><span className="max-full:hidden">Clipboard</span></>}>
          <ClipboardPanel {...controls.clipboard} />
        </Panel>
        {controls.helper && (
          <Button look="text" aria-pressed={controls.helper.open} onClick={controls.helper.toggle} className={`${tool} aria-pressed:bg-high aria-pressed:text-ink`}>
            <Sparkles aria-hidden="true" size={17} />AI helper
          </Button>
        )}
      </>}
      {wide
        ? <Button look="text" onClick={onFull} className={tool}>{full ? <Minimize aria-hidden="true" size={17} /> : <Maximize aria-hidden="true" size={17} />}{full ? EXIT : 'Full screen'}</Button>
        : <Icon icon={full ? Minimize : Maximize} label={full ? EXIT : 'Full screen'} onClick={onFull} />}
      {controls && <More {...controls} wide={wide} />}
    </nav>
  )
}

/** A button that opens something with more than a few lines. `named`: its words are not always there. */
function Panel({ label, named = false, button, children }: { label: string; named?: boolean; button: ReactNode; children: ReactNode }) {
  const { popup, opener } = usePopup('dialog')
  return <>
    <Button look="text" aria-label={named ? label : undefined} title={label} {...opener} className={`${tool} aria-expanded:bg-high aria-expanded:text-ink`}>
      {button}<ChevronDown aria-hidden="true" size={15} className="text-quiet" />
    </Button>
    {popup && <Popup {...popup} label={label} className="w-[368px] !pt-3">{children}</Popup>}
  </>
}

/** Says that the connection is slow, so that nobody looks for the fault in the other PC. */
const Slow = ({ speed, short }: { speed: Speed; short: boolean }) => (
  <p role="status" title={speed === 'good' ? undefined : SPEEDS[speed]} className={`flex shrink-0 items-center gap-1.5 text-note empty:hidden ${speed === 'verySlow' ? 'text-fail' : 'text-warn'}`}>
    {speed !== 'good' && <><SignalLow aria-hidden="true" size={17} /><span className={short ? 'sr-only' : 'mr-1'}>{SPEEDS[speed]}</span></>}
  </p>
)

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
