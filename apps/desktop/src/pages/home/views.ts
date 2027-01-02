import alpine from '../../assets/alpine.jpg'
import dusk from '../../assets/dusk.jpg'
import type { Device } from '../../lib/remote'

/** Two pictures in several colours, so that people know a PC by its picture. Never one of its screen. */
const views = [
  { src: alpine }, { src: dusk },
  { src: alpine, filter: 'hue-rotate(75deg)' }, { src: dusk, filter: 'hue-rotate(-32deg) saturate(.9)' },
  { src: alpine, filter: 'hue-rotate(215deg) saturate(.8)' }, { src: dusk, filter: 'hue-rotate(38deg) saturate(.85)' },
]

/** The picture of a PC. It does not depend on what was used last, so it stays the same. */
export function view(devices: Device[], id: string): { src: string; filter?: string } {
  const pcs = devices.filter(({ platform }) => platform === 'windows').map(one => one.id).sort()
  return views[Math.max(0, pcs.indexOf(id)) % views.length]
}
