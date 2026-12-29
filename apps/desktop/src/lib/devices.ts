// The loudspeakers and microphones of this PC, and which of them NodeDesk uses.

export type Kind = 'speaker' | 'microphone'
export type Device = { id: string; name: string }

const kinds: Record<Kind, MediaDeviceKind> = { speaker: 'audiooutput', microphone: 'audioinput' }
const listeners = new Set<() => void>()
const now: Partial<Record<Kind, string>> = {}

/** Which one somebody chose. Empty: the one that Windows uses. */
export function chosen(kind: Kind): string {
  if (now[kind] === undefined) {
    try {
      now[kind] = localStorage.getItem(kind) ?? ''
    } catch {
      now[kind] = ''
    }
  }
  return now[kind]!
}

export function choose(kind: Kind, id: string) {
  now[kind] = id
  // Until the next start it counts also if it cannot be kept.
  try { localStorage.setItem(kind, id) } catch { /* nothing to do */ }
  listeners.forEach(tell => tell())
}

export function onChoice(tell: () => void) {
  listeners.add(tell)
  return () => void listeners.delete(tell)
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
