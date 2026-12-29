/** Runs in the page and returns what is wrong with it, as JSON. It must not use anything from outside. */
export function probe() {
  const wrong = []
  const colour = text => {
    const [r, g, b, a = 1] = text.match(/[\d.]+/g).map(Number)
    return { r, g, b, a }
  }
  const over = (a, b) => ({ r: a.r * a.a + b.r * (1 - a.a), g: a.g * a.a + b.g * (1 - a.a), b: a.b * a.a + b.b * (1 - a.a), a: 1 })
  const light = ({ r, g, b }) => {
    const [x, y, z] = [r, g, b].map(v => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4))
    return 0.2126 * x + 0.7152 * y + 0.0722 * z
  }
  const contrast = (a, b) => {
    const [more, less] = [light(a), light(b)].sort((x, y) => y - x)
    return (more + 0.05) / (less + 0.05)
  }
  const behind = element => {
    const layers = []
    for (let one = element; one; one = one.parentElement) layers.unshift(colour(getComputedStyle(one).backgroundColor))
    return layers.reduce((below, layer) => over(layer, below), { r: 0, g: 0, b: 0, a: 1 })
  }
  const shown = element => element.checkVisibility({ visibilityProperty: true }) && !element.closest('.sr-only, svg, script, style, [inert]')
  const named = element => (element.getAttribute('aria-label') ?? element.textContent).trim().slice(0, 80)

  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
  for (let node; (node = texts.nextNode());) {
    const element = node.parentElement
    const text = node.textContent.trim()
    if (!text || !shown(element)) continue
    const style = getComputedStyle(element)
    // What cannot be pressed at the moment may be paler.
    const able = !element.closest(':disabled, [aria-disabled=true]')
    const ground = behind(element)
    const seen = contrast(over(colour(style.color), ground), ground)
    if (able && seen < 4.5) wrong.push(`HARD TO READ, contrast ${seen.toFixed(2)}: ${text}`)
    if (parseFloat(style.fontSize) < 12) wrong.push(`TOO SMALL: ${text}`)
    // Long names may end in dots, if the whole name is there for whoever points at it.
    const dots = style.textOverflow === 'ellipsis' || style.webkitLineClamp !== 'none'
    const cut = element.scrollWidth > element.clientWidth + 1 || (dots && element.scrollHeight > element.clientHeight + 1)
    if (cut && element.clientWidth && !(dots && element.closest('[title]'))) wrong.push(`CUT OFF: ${text}`)
    const { left, right } = element.getBoundingClientRect()
    // The list of tabs goes sideways, and the one in front is always in sight.
    if ((right > innerWidth + 0.5 || left < -0.5) && !element.closest('[role=tab][aria-selected=false]')) wrong.push(`OUTSIDE: ${text}`)
  }
  for (const element of document.querySelectorAll('button, a, input, select, textarea, summary')) {
    if (!shown(element)) continue
    const { width, height, right } = element.getBoundingClientRect()
    if (!named(element) && !element.labels?.length && !element.getAttribute('aria-labelledby')) wrong.push(`NO NAME: ${element.outerHTML.slice(0, 100)}`)
    if (element.matches('button') && Math.min(width, height) < 24) wrong.push(`HARD TO HIT, ${Math.round(width)} x ${Math.round(height)}: ${named(element)}`)
    // The picture of another PC can be larger than the window.
    if (right > innerWidth + 0.5 && !element.matches('textarea')) wrong.push(`OUTSIDE: ${named(element)}`)
  }
  for (const element of document.querySelectorAll('body *')) {
    if (!shown(element) || !/auto|scroll/.test(getComputedStyle(element).overflowY)) continue
    // Whoever scrolls has to see at least one thing whole.
    const { clientHeight, scrollHeight } = element
    if (scrollHeight > clientHeight + 1 && clientHeight < 80) wrong.push(`NO ROOM, ${clientHeight} of ${scrollHeight}: ${named(element)}`)
  }
  if (document.documentElement.scrollWidth > innerWidth) wrong.push(`THE PAGE GOES SIDEWAYS: ${document.documentElement.scrollWidth}`)
  const ids = [...document.querySelectorAll('[id]')].map(({ id }) => id)
  for (const id of new Set(ids.filter((id, n) => ids.indexOf(id) !== n))) wrong.push(`TWICE THE SAME ID: ${id}`)
  return JSON.stringify([...new Set(wrong)])
}
