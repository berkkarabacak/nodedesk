import { Clipboard, FileDown, FileUp, Maximize, Mic, Minimize, Monitor, SignalLow, Volume2, VolumeX, type LucideIcon } from 'lucide-react'
import { useSyncExternalStore, type ComponentProps, type MouseEvent, type ReactNode } from 'react'
import { Popup, useMenu, usePopup } from '../../components/Menu'
import { Button, Icon } from '../../components/parts'
import type { View as Look } from '../../lib/choices'
import type { Choices, Display } from '../../lib/remote'
import type { Speed } from '../../lib/speed'
import { EXIT, GET, road, SPEEDS, type Road } from '../../lib/words'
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
  /** Between a tab and a window of its own, if the app has windows. */
  move: { own: boolean; go: () => void } | null
  /** Presses these keys together on the other PC. */
  onKeys: (keys: readonly number[]) => void
  /** The shortcuts that the person has made on a phone. */
  mine: Choices['mine']
  /** Saves what is seen now. */
  onPicture: () => void
  speed: Speed
  road: Road
  /** Null if that PC has none. */
  helper: { open: boolean; toggle: () => void } | null
  /** Null if that PC does not know what to do with files. */
  onSend: (() => void) | null
  /** Null if that PC cannot say what is marked there. */
  onGet: (() => void) | null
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

/** From this width on, everything has room in the bar. The same as `two` in tailwind.config.js. */
const WIDE = '(min-width: 600px)'

function useWide(): boolean {
  return useSyncExternalStore(tell => {
    const query = window.matchMedia?.(WIDE)
    query?.addEventListener('change', tell)
    return () => query?.removeEventListener('change', tell)
  }, () => window.matchMedia?.(WIDE).matches ?? true)
}

/** Its list is open. */
const opens = 'aria-expanded:bg-high aria-expanded:text-ink'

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
      <Slow speed={controls?.speed ?? 'good'} way={controls?.road ? road(controls.road, controls.pc) : ''} short={!wide} />
      {controls && wide && controls.displays.length > 1 && (
        <Choice icon={Monitor} label="Screen" value={controls.display} options={controls.displays.map(({ id, name }) => [id, name] as const)} onChange={controls.onDisplay} />
      )}
      {controls?.onSend && <Icon icon={FileUp} label="Send files" onClick={controls.onSend} />}
      {controls?.onGet && wide && <Icon icon={FileDown} label={GET[0]} aria-description={GET[1]} onClick={controls.onGet} />}
      {controls && (wide || speaks(controls.sound)) && (
        <Panel label="Sound" name={sounding(controls)} button={<Sounding {...controls} />}><SoundPanel {...controls} /></Panel>
      )}
      {controls && wide && (
        <Panel label="Clipboard" button={<><Clipboard aria-hidden="true" size={18} /><New nth={controls.clipboard.nth} /></>}>
          <ClipboardPanel {...controls.clipboard} />
        </Panel>
      )}
      <Icon icon={full ? Minimize : Maximize} label={full ? EXIT : 'Full screen'} onClick={onFull} />
      {controls && <More {...controls} wide={wide} />}
    </nav>
  )
}

/** The programs there hear the microphone here. */
const speaks = ({ talks, hears }: SoundControls) => talks && hears

/** What the button for the sound says, because its symbol alone is not read out. */
export const sounding = ({ look, sound }: Pick<Controls, 'look' | 'sound'>) =>
  `${look.sound ? 'Sound' : 'Sound off'}${speaks(sound) ? ', microphone on' : ''}`

/** While the microphone is on, that can be seen without opening anything. */
function Sounding({ look, sound }: Controls) {
  const Sign = look.sound ? Volume2 : VolumeX
  return <>
    <Sign aria-hidden="true" size={18} className={speaks(sound) ? 'text-accent' : ''} />
    {speaks(sound) && <Mic aria-hidden="true" size={16} className="text-accent" />}
  </>
}

/** Lights up for a moment when something else was copied. */
const New = ({ nth }: { nth: number }) => nth > 0 && (
  <span key={nth} aria-hidden="true" data-new={nth} className="absolute right-1.5 top-1.5 h-2 w-2 animate-new rounded-full bg-accent opacity-0" />
)

/** A button that opens something with more than a few lines. `name`: what the button says if that is not only its label. */
function Panel({ label, name = label, button, children }: { label: string; name?: string; button: ReactNode; children: ReactNode }) {
  const { popup, opener } = usePopup('dialog')
  return <>
    <Button look="text" aria-label={name} title={name} {...opener} className={`relative min-w-10 !gap-1 !px-2.5 ${opens}`}>{button}</Button>
    {popup && <Popup {...popup} label={label} className="w-[400px] !p-0">{children}</Popup>}
  </>
}

/** Says that the connection is slow, so that nobody looks for the fault in the other PC. */
const Slow = ({ speed, way, short }: { speed: Speed; way: string; short: boolean }) => (
  <p role="status" title={speed === 'good' ? undefined : `${SPEEDS[speed]}. ${way}`.trim()} className={`flex shrink-0 items-center gap-1.5 text-note empty:hidden ${speed === 'verySlow' ? 'text-fail' : 'text-warn'}`}>
    {speed !== 'good' && <><SignalLow aria-hidden="true" size={17} /><span className={short ? 'sr-only' : 'mr-1'}>{SPEEDS[speed]}</span></>}
  </p>
)

type ChoiceProps<T> = {
  label: string
  value: T
  options: readonly (readonly [T, string])[]
  onChange: (value: T) => void
  icon: LucideIcon
}

/** A button that opens a list with one chosen line. */
function Choice<T extends string | number>({ label, value, options, onChange, icon }: ChoiceProps<T>) {
  const chosen = options.find(([id]) => id === value)?.[1] ?? ''
  const { menu, opener } = useMenu(label, options.map(([id, name]) => ({ label: name, chosen: id === value, onSelect: () => onChange(id) })))
  return <>
    <Icon icon={icon} label={`${label}: ${chosen}`} {...opener} className={opens} />
    {menu}
  </>
}
