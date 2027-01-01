// Keys that lead from one PC to another, in whichever window of NodeDesk. The person chooses them in the settings.

import type { Choices, Device } from './remote'

type Press = Pick<KeyboardEvent, 'key' | 'keyCode' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'getModifierState'>

/** Where keys lead: to the next open PC, to the one before, or to the PC with this id. */
export type Jump = { to: string; name: string; keys: string }

export const NEXT = 'next'
export const PREVIOUS = 'previous'
/** Opens the controls of a PC. Nobody can change it, so that there is always a way out. */
export const CONTROLS = 'Ctrl+Alt+Home'
/** What NodeDesk needs for something else. */
const TAKEN = [CONTROLS, 'Ctrl+Alt+F9']

const NAMED = ['PageDown', 'PageUp', 'End', 'Insert', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown']

/** These keys as they are kept, such as `Ctrl+Alt+PageDown`. Null if they cannot be used for this. */
export function keysOf(press: Press): string | null {
  // AltGr writes letters. Windows also reports it as Ctrl and Alt.
  if (press.metaKey || press.getModifierState('AltGraph')) return null
  const held = [press.ctrlKey && 'Ctrl', press.altKey && 'Alt', press.shiftKey && 'Shift'].filter(Boolean)
  // With only one of them it would be missing on the other PC.
  if (held.length < 2) return null
  // The number of the key follows the keyboard layout, and what it writes does not help together with Ctrl and Alt.
  const vk = press.keyCode
  const last = NAMED.includes(press.key) ? press.key
    : (vk >= 48 && vk <= 57) || (vk >= 65 && vk <= 90) ? String.fromCharCode(vk) : vk >= 112 && vk <= 123 ? `F${vk - 111}` : null
  return last && [...held, last].join('+')
}

/** As people read it. */
export const shown = (keys: string) => keys.replace('Page', 'Page ').replace('Arrow', '')

/** All of them, with the keys that the person has chosen or else with the first ones. Without keys it is `''`. */
export function jumps(kept: Choices | null | undefined, devices: Pick<Device, 'id' | 'name' | 'platform'>[]): Jump[] {
  const own = kept?.jumps ?? {}
  const pcs = devices.filter(({ platform }) => platform === 'windows').sort((one, other) => one.name.localeCompare(other.name) || (one.id < other.id ? -1 : 1))
  const first: [string, string, string][] = [
    [NEXT, 'Next open PC', 'Ctrl+Alt+PageDown'], [PREVIOUS, 'Previous open PC', 'Ctrl+Alt+PageUp'],
    ...pcs.map(({ id, name }, at): [string, string, string] => [id, name, at < 9 ? `Ctrl+Alt+${at + 1}` : '']),
  ]
  const chosen = Object.values(own)
  // What the person has chosen for one is not there for another one.
  return first.map(([to, name, keys]) => ({ to, name, keys: own[to] ?? (chosen.includes(keys) ? '' : keys) }))
}

/** Why these keys cannot lead there. */
export function wrong(keys: string, to: string, all: Jump[]): string {
  if (TAKEN.includes(keys)) return `NodeDesk needs ${shown(keys)} for something else.`
  const other = all.find(one => one.keys === keys && one.to !== to)
  return other ? `${shown(keys)} is already there for “${other.name}”.` : ''
}
