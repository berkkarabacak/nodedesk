// What a key means for the other PC.

type Press = Pick<KeyboardEvent, 'key' | 'keyCode' | 'ctrlKey' | 'altKey' | 'metaKey' | 'getModifierState'>

/** Caps Lock, Num Lock, Scroll Lock and the keys for sleep, volume and media. */
const forThisPc = (vk: number) => [20, 95, 144, 145].includes(vk) || (vk >= 166 && vk <= 183)

/**
 * The Windows key to press on the other PC, `text` if this key writes
 * something, or null if it is meant for this PC. `whole` is true while even
 * the Windows key belongs to the other PC.
 *
 * `keyCode` is the Windows virtual-key code and follows the keyboard layout,
 * so that Ctrl+Z stays Ctrl+Z on every keyboard.
 */
export function meaning(press: Press, whole: boolean): number | 'text' | null {
  const { key, keyCode } = press
  // Windows is still putting a letter together from several keys, or a program writes one without a key.
  if (key === 'Dead' || keyCode === 229 || keyCode === 231) return 'text'
  if (forThisPc(keyCode)) return null
  // Without this, one press of the Windows key would open the Start menu on both PCs.
  if (!whole && (press.metaKey || key === 'Meta')) return null
  // AltGr writes letters. Windows also reports it as Ctrl and Alt.
  const altGr = press.getModifierState('AltGraph')
  if (key === 'AltGraph') return null
  const combined = !altGr && (press.ctrlKey || press.altKey || press.metaKey)
  const named = /^[A-Z][A-Za-z0-9]+$/.test(key)
  // The space bar also presses buttons, which written text does not.
  if (!named && !combined && key !== ' ') return 'text'
  return keyCode > 0 && keyCode < 229 ? keyCode : null
}
