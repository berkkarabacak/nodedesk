// The loudspeakers and microphones of this PC, and which of them NodeDesk uses.

export type Kind = 'speaker' | 'microphone'
export type Device = { id: string; name: string }

const kinds: Record<Kind, MediaDeviceKind> = { speaker: 'audiooutput', microphone: 'audioinput' }
const listeners = new Set<() => void>()
/** Choices that could not be saved still count in this window. */
const unsaved: Record<string, string | null> = {}
const AUTOMATIC = 'microphoneDefault'
const offKey = (pc: string) => `microphoneOff.${pc}`
const owns = (key: string) => Object.prototype.hasOwnProperty.call(unsaved, key)

function read(key: string): string | null {
  if (owns(key)) return unsaved[key]
  try { return localStorage.getItem(key) } catch { return null }
}

function save(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key)
    else localStorage.setItem(key, value)
    delete unsaved[key]
  } catch {
    unsaved[key] = value
  }
  listeners.forEach(tell => tell())
}

/** Which one somebody chose. Empty: the one that Windows uses. */
export function chosen(kind: Kind): string {
  return read(kind) ?? ''
}

export function choose(kind: Kind, id: string) {
  save(kind, id)
}

/** Whether a microphone starts by itself on PCs that are opened. */
export function microphoneDefault(): boolean {
  return read(AUTOMATIC) !== 'off'
}

export function chooseMicrophoneDefault(on: boolean) {
  save(AUTOMATIC, on ? null : 'off')
}

/** Whether the microphone starts on this PC, unless somebody turned it off there. */
export function microphoneStarts(pc: string): boolean {
  return microphoneDefault() && read(offKey(pc)) === null
}

/** Only this choice is kept. The other PC ending the microphone does not call it. */
export function chooseMicrophone(pc: string, on: boolean) {
  save(offKey(pc), on ? null : 'off')
}

function changed(event: StorageEvent) {
  if (event.key === null) {
    for (const key of Object.keys(unsaved)) delete unsaved[key]
  } else {
    delete unsaved[event.key]
  }
  listeners.forEach(tell => tell())
}

export function onChoice(tell: () => void) {
  if (!listeners.size) window.addEventListener('storage', changed)
  listeners.add(tell)
  return () => {
    listeners.delete(tell)
    if (!listeners.size) window.removeEventListener('storage', changed)
  }
}

/** The browser tells their names only after the microphone was used once. The first one is what Windows uses. */
export async function devices(kind: Kind): Promise<Device[]> {
  const all = await navigator.mediaDevices?.enumerateDevices().catch(() => []) ?? []
  const mine = all.filter(one => one.kind === kinds[kind])
  const usual = mine.find(({ deviceId }) => deviceId === 'default')?.label.replace(/^[^-]+ - /, '')
  const word = kind === 'speaker' ? 'Speakers' : 'Microphone'
  return [
    { id: '', name: usual ? `As in Windows: ${usual}` : 'As in Windows' },
    ...mine.filter(({ deviceId }) => deviceId && deviceId !== 'default' && deviceId !== 'communications')
      .map(({ deviceId, label }, n) => ({ id: deviceId, name: label || `${word} ${n + 1}` })),
  ]
}
