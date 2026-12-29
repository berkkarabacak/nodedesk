/** What a screen reader has to say a name for. */
const NAMED = new Set([
  'button', 'link', 'textbox', 'searchbox', 'checkbox', 'switch', 'radio', 'radiogroup', 'combobox', 'slider', 'tab', 'tablist', 'menu',
  'menuitem', 'menuitemradio', 'dialog', 'region', 'progressbar', 'image',
])

/** Runs in the page and remembers everything that the Tab key has to reach. It must not use anything from outside. */
function expect() {
  const inside = document.querySelector('dialog:modal') ?? document
  window.stops = [...inside.querySelectorAll('a[href], button, input, select, textarea, summary, [tabindex]')].filter(element =>
    element.tabIndex >= 0 && !element.disabled && !element.closest('[inert]') && element.checkVisibility({ visibilityProperty: true }))
  window.reached = new Set()
  return window.stops.length
}

/** Runs in the page after every press: where the focus is, and what is wrong there. */
function look() {
  const element = document.activeElement
  const name = (element.getAttribute('aria-label') ?? element.labels?.[0]?.textContent ?? element.textContent).trim().slice(0, 60)
  const picture = element.matches('textarea[aria-label^="Screen of"]')
  if (element === document.body) return { wrong: [] }
  const wrong = []
  window.reached?.add(element)
  const style = getComputedStyle(element)
  const { left, top, right, bottom, width, height } = element.getBoundingClientRect()
  const ring = style.outlineStyle === 'none' ? 0 : parseFloat(style.outlineWidth)
  // The other PC shows itself where its keys go, and nobody can press a title. Windows may make two pixels a little less.
  if (!picture && element.tabIndex >= 0 && ring < 1.5) wrong.push(`NO SIGN OF THE FOCUS: ${name}`)
  // In a tab, the sign is inside.
  const around = Math.max(ring + parseFloat(style.outlineOffset), 0)
  let edge
  for (let one = element.parentElement; one && !picture; one = one.parentElement) {
    const { overflowX, overflowY } = getComputedStyle(one)
    if (overflowX === 'visible' && overflowY === 'visible') continue
    const box = one.getBoundingClientRect()
    const cuts = { left: box.left - left, top: box.top - top, right: right - box.right, bottom: bottom - box.bottom }
    const hidden = Object.entries(cuts).filter(([, cut]) => cut + around > 1)
    // The browser moves nothing that is in sight already, so at the edge of a list one of the four lines can be missing.
    if (hidden.length === 1 && hidden[0][1] < 0.5 && ([overflowX, overflowY].includes('auto') || hidden[0][0] === edge)) {
      edge = hidden[0][0]
      continue
    }
    for (const [side, cut] of hidden) wrong.push(`THE SIGN OF THE FOCUS IS CUT, ${Math.round(cut + around)} pixels, ${side}: ${name}`)
    if (getComputedStyle(one).position === 'fixed') break
  }
  // Enlarged, the picture of another PC goes on outside.
  if (picture) return { wrong, picture }
  if (left < -0.5 || top < -0.5 || right > innerWidth + 0.5 || bottom > innerHeight + 0.5) wrong.push(`THE FOCUS IS OUTSIDE: ${name}`)
  const there = document.elementFromPoint(left + width / 2, top + height / 2)
  if (!element.contains(there) && !there?.contains(element)) wrong.push(`THE FOCUS IS BEHIND SOMETHING: ${name}`)
  return { wrong, picture }
}

/** Runs in the page at the end. */
function missed() {
  return window.stops.filter(element => element.isConnected && !window.reached.has(element))
    .map(element => (element.getAttribute('aria-label') ?? element.textContent).trim().slice(0, 60) || element.outerHTML.slice(0, 100))
}

/**
 * Goes through the page with nothing but the keyboard and reads it the way a screen reader does. Returns what is wrong.
 * `send` talks to the browser, `ask` runs something in the page.
 */
export async function walk(send, ask) {
  const run = async work => JSON.parse(await ask(`JSON.stringify((${work})())`))
  const press = async (key, code, modifiers = 0) => {
    const which = { key, code: key, windowsVirtualKeyCode: code, modifiers }
    await send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...which })
    await send('Input.dispatchKeyEvent', { type: 'keyUp', ...which })
    // The page may still move something into sight.
    await new Promise(done => setTimeout(done, 30))
  }
  const wrong = new Set()
  /** Looks where the focus is now. Returns whether that is the picture of another PC. */
  const see = async () => {
    const { wrong: more, picture } = await run(look)
    for (const one of more) wrong.add(one)
    return picture
  }
  // In a menu, the arrows go from line to line, and Tab closes it.
  for (let n = await ask('document.querySelectorAll("[role=menu] button").length'); n > 0; n--) {
    await press('ArrowDown', 40)
    await see()
  }
  const count = await run(expect)
  const other = await ask('!!document.querySelector(\'textarea[aria-label^="Screen of"]\')')
  // The picture of another PC keeps the Tab key for itself, so everything around it is reached from the controls.
  for (const back of other ? [false, true] : [false]) {
    if (other) await press('Home', 36, 1 | 2)
    else await press('Tab', 9)
    for (let n = 0; n < count + 2 && !(await see()); n++) await press('Tab', 9, back ? 8 : 0)
  }
  for (const name of await run(missed)) wrong.add(`THE KEYBOARD DOES NOT GET THERE: ${name}`)

  // A question lies over the page, and nothing else is read out then.
  const question = await ask('!!document.querySelector("dialog:modal")')
  const { nodes } = await send('Accessibility.getFullAXTree')
  const heard = nodes.filter(({ ignored }) => !ignored).map(({ role, name, description, properties = [] }) => ({
    role: role?.value, name: name?.value?.trim() ?? '', more: description?.value ?? '', level: properties.find(({ name }) => name === 'level')?.value.value,
  }))
  for (const { role, name } of heard) if (NAMED.has(role) && !name) wrong.add(`A SCREEN READER SAYS ONLY: ${role}`)
  const mains = heard.filter(({ role }) => role === 'main').length
  if (mains !== 1 && !question) wrong.add(`MAIN PARTS OF THE PAGE: ${mains}`)
  // "Try again: Letter.pdf" says what it is about, so two of them do the same.
  const buttons = heard.filter(({ role, name }) => ['button', 'link', 'switch'].includes(role) && !name.includes(': ')).map(({ name, more }) => `${name} ${more}`.trim())
  for (const name of new Set(buttons.filter((name, n) => buttons.indexOf(name) !== n))) wrong.add(`THE SAME NAME TWICE: ${name}`)
  let level = question ? 1 : 0
  for (const heading of heard.filter(({ role }) => role === 'heading')) {
    if (heading.level > level + 1) wrong.add(`A HEADING IS MISSING BEFORE: ${heading.name}`)
    level = heading.level
  }
  return [...wrong]
}
