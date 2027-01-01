import type { Device } from './remote'

export type Pc = Pick<Device, 'id' | 'name'>

/** How it goes with a connection: somebody waits for it, it is there, or it is over and somebody has to do something. */
export type Going = 'busy' | 'on' | 'over'

/** A PC that is open. `tab` is its number, which never comes again. */
export type Open = {
  tab: number; pc: Pc; going: Going
  /** It comes from a window of its own, and its connection goes on. */
  handed?: boolean
  /** It is about to get a window of its own. `pulled`: somebody pulled it out with the pointer. */
  out?: { pulled: boolean }
}

/** The PCs that are open, and which one is in front. Zero is the start page. */
export type Tabs = { open: Open[]; front: number; last: number }

export type Turn =
  | { t: 'open'; pc: Pc }
  | { t: 'front'; tab: number }
  /** To the next one (1) or the one before (-1). */
  | { t: 'step'; by: 1 | -1 }
  | { t: 'going'; tab: number; going: Going }
  /** It goes from here into another window. */
  | { t: 'out'; tab: number; pulled: boolean }
  /** It comes from another window. */
  | { t: 'back'; pc: Pc; tab: number; handed: boolean }
  | { t: 'close'; tab: number }
  /** Nobody is signed in any more. */
  | { t: 'none' }

export const nothing: Tabs = { open: [], front: 0, last: 0 }

/**
 * The numbers begin with the time in seconds. A PC in a window of its own keeps its number while this page is closed and
 * opened again, so the new page must not begin with the same ones.
 */
export const begin = (now: number): Tabs => ({ ...nothing, last: Math.floor(now / 1000) })

export function turn(tabs: Tabs, what: Turn): Tabs {
  const { open, front, last } = tabs
  switch (what.t) {
    case 'open': {
      // A PC is open only once. The other tab would end the connection of this one.
      const there = open.find(({ pc }) => pc.id === what.pc.id)
      if (there) return { ...tabs, front: there.tab }
      const tab = last + 1
      return { open: [...open, { tab, pc: { id: what.pc.id, name: what.pc.name }, going: 'busy' }], front: tab, last: tab }
    }
    case 'front':
      return what.tab === front || (what.tab && !open.some(({ tab }) => tab === what.tab)) ? tabs : { ...tabs, front: what.tab }
    case 'step': {
      const all = [0, ...open.map(({ tab }) => tab)]
      return { ...tabs, front: all[(all.indexOf(front) + what.by + all.length) % all.length] }
    }
    case 'going':
      return { ...tabs, open: open.map(one => (one.tab === what.tab ? { ...one, going: what.going } : one)) }
    case 'out':
      return { ...tabs, open: open.map(one => (one.tab === what.tab ? { ...one, out: { pulled: what.pulled } } : one)) }
    case 'back': {
      const { tab, handed, pc: { id, name } } = what
      const there = open.find(one => one.pc.id === id)
      if (there) return { ...tabs, front: there.tab }
      return { open: [...open, { tab, pc: { id, name }, going: 'busy', handed }], front: tab, last }
    }
    case 'close': {
      const here = open.findIndex(({ tab }) => tab === what.tab)
      if (here < 0) return tabs
      const rest = open.filter(({ tab }) => tab !== what.tab)
      // To the one that takes its place, or the one before, and only without any other to the start page.
      const next = rest[here] ?? rest[here - 1]
      return { open: rest, front: front === what.tab ? next?.tab ?? 0 : front, last }
    }
    case 'none':
      return open.length || front ? { open: [], front: 0, last } : tabs
  }
}
