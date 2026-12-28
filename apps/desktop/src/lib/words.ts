// The sentences of docs/one-app.md, so that the phone and the PC say the same.

import type { Account, Device, Files, HelperLine, HelperState, Link, Offer, ScreenState, Why } from './remote'

const DAY = 86_400_000
const SIGN_IN = 'Sign in with the same Google account on all your devices. They find each other by themselves.'

/** A title and what belongs below it. */
export type Notice = [title: string, text: string]

/** What the page for signing in says. */
export function signingIn({ state, problem }: Account): Notice {
  if (state === 'opening') return ['Continue in your browser', 'Choose your Google account there.']
  switch (problem) {
    case null:
      return ['See and control your PCs from anywhere', SIGN_IN]
    case 'noInternet':
      return ['This PC has no internet connection', 'Sign in as soon as it is back.']
    case 'cancelled':
      return ['You are not signed in yet', SIGN_IN]
    case 'ended':
      return ['Google asks you to sign in again', SIGN_IN]
    case 'removed':
      return ['This PC was removed from your devices', 'Sign in to add it again.']
    case 'unavailable':
      return ['This copy of NodeDesk cannot sign in', 'Install the newest one.']
    case 'full':
      return ['Your Google account has no space left', 'Free some up there and try again.']
    default:
      return ['Signing in did not work', 'Try again in a moment.']
  }
}

export const nobody: Notice = [
  'No other devices yet', 'Install NodeDesk on your phone or on another PC and sign in there with the same account.',
]

export const removing = (name: string): Notice =>
  [`Remove ${name}?`, `NodeDesk is signed out there. ${name} cannot connect until somebody signs in there again.`]

/**
 * What the list says about a device. `offline`: this PC has no internet connection, so it cannot find out more.
 * What a PC said some time ago never reads like what it says now.
 */
export function whereabouts({ platform, here, seen, used }: Device, connected: boolean, offline = false, now = Date.now()): string {
  if (connected) return 'Connected now'
  switch (here) {
    case 'yes':
      return 'Online'
    case 'off':
      return 'Connections are turned off there'
    case 'no':
      return seen === null ? 'Offline' : `Offline · last online ${ago(seen, now)}`
    default:
      if (platform !== 'windows') return lastUsed(used, now)
      if (seen !== null) return `Last online ${ago(seen, now)}`
      return offline ? lastUsed(used, now) : 'Checking…'
  }
}

/** What went wrong. Null if the person left. */
function ended(why: Why, pc: string): string | null {
  switch (why) {
    case 'closed':
      return null
    case 'noInternet':
      return 'This PC has no internet connection.'
    case 'removed':
      return `${pc} does not know this PC. Check that both are signed in with the same Google account.`
    case 'oldVersion':
      return 'NodeDesk is older on one of the two devices. Update it on both.'
    case 'off':
      return `Connections are turned off on ${pc}. Turn them on in NodeDesk there.`
    case 'replaced':
      return `Another device is connected to ${pc} now.`
    case 'endedThere':
      return `The connection was ended on ${pc}.`
    default:
      return `${pc} does not answer. Check that it is on, connected to the internet and that NodeDesk is open there.`
  }
}

/** What to say over the picture of another PC. Null while there is nothing to say. */
export function news(link: Link, screen: ScreenState, seen: boolean, pc: string): string | null {
  if (link.state === 'ended') return ended(link.why, pc)
  if (link.state === 'reconnecting') return 'The connection was lost. Trying again…'
  if (link.state === 'connected') {
    if (screen === 'locked') return `${pc} is locked or Windows asks for permission. Only someone at the PC can continue here.`
    if (screen === 'off') return `${pc} has no screen to show right now. If it is a laptop with a closed lid, open the lid or connect a monitor. Trying again…`
    if (seen) return null
  }
  return `Connecting to ${pc}…`
}

/** Why a click or a key did not arrive. `all`: nothing arrives, wherever it goes. */
export const refused = (all = false) => all
  ? 'Windows does not let NodeDesk click or type while a program that runs as administrator is in front. Someone at the PC has to close it.'
  : 'Windows does not let NodeDesk click or type in this window, because its program runs as administrator. You can change that in NodeDesk on the PC, under Settings.'

/** What the helper of the other PC is for, or what it is doing. */
export function helping(state: HelperState, pc: string): string {
  switch (state) {
    case 'off':
      return `The helper is turned off on ${pc}. Turn it on in NodeDesk there, under Settings.`
    case 'working':
      return 'Working…'
    case 'paused':
      return `Paused, so that you can use ${pc} yourself.`
    default:
      return `Say what you want done on ${pc}. An AI does it while you watch. It can make mistakes: stop it at any time, or use ${pc} yourself and it pauses. While it works, pictures of the whole screen go to the AI service.`
  }
}

/** The last thing that the helper said is a question, and nobody has answered it. */
export function asks(lines: HelperLine[]): boolean {
  const said = lines.filter(({ who }) => who === 'helper' || who === 'person').pop()
  return said?.who === 'helper' && /[?？؟]$/.test(said.text.trimEnd())
}

const midnight = (time: number) => new Date(time).setHours(0, 0, 0, 0)

/** `seconds` since 1970, for the middle of a sentence. The phone counts in the same way. */
export function ago(seconds: number, now = Date.now()): string {
  const then = seconds * 1000
  const minutes = Math.floor((now - then) / 60_000)
  if (minutes < 1) return 'just now'
  if (minutes < 60) return minutes === 1 ? 'a minute ago' : `${minutes} minutes ago`
  const days = Math.round((midnight(now) - midnight(then)) / DAY)
  const hours = Math.floor(minutes / 60)
  if (days === 0) return hours === 1 ? 'an hour ago' : `${hours} hours ago`
  if (days === 1) return 'yesterday'
  const year = new Date(then).getFullYear() === new Date(now).getFullYear() ? undefined : 'numeric'
  return `on ${new Date(then).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year })}`
}

/** `seconds` since 1970, as the native half counts. */
export function lastUsed(seconds: number | null, now = Date.now()): string {
  if (seconds === null) return 'Not used yet'
  const used = seconds * 1000
  const days = Math.round((midnight(now) - midnight(used)) / DAY)
  if (days <= 0) return 'Used today'
  if (days === 1) return 'Used yesterday'
  if (days < 30) return `Used ${days} days ago`
  return `Used on ${new Date(used).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' })}`
}

/** 1000 bytes are a KB, as on the phone. */
export function amount(bytes: number): string {
  if (bytes < 1000) return bytes === 1 ? '1 byte' : `${bytes} bytes`
  const units = ['KB', 'MB', 'GB', 'TB']
  let [value, unit] = [bytes / 1000, 0]
  // What would be rounded to 1000 belongs to the next one.
  while (value >= 999.5 && unit < units.length - 1) [value, unit] = [value / 1000, unit + 1]
  return `${value < 9.95 ? Number(value.toFixed(1)) : Math.round(value)} ${units[unit]}`
}

const FOLDERS = 'Folders do not work yet. Pack them into a zip file first.'

/** What the other PC offers, and what is missing in it. The first is null if there are only folders. */
export function offered({ files, folders, more }: Offer): [string | null, string | null] {
  const size = amount(files.reduce((sum, file) => sum + file.size, 0))
  const what = files.length === 1 ? `${files[0].name}, ${size}` : `${files.length} files, ${size}`
  return [files.length ? what : null, folders ? FOLDERS : more ? `Only the first ${files.length} files.` : null]
}

/** What happens with files, or how it ended. */
export function progress(files: Files, pc: string): string {
  const { job, name, nth, count } = files
  const send = job === 'send'
  if (files.state === 'moving') return `${send ? 'Sending' : 'Saving'} ${count > 1 ? `file ${nth} of ${count}` : name}…`
  if (files.state === 'done') return `${count > 1 ? `${count} files are` : `${name} is`} in ${send ? `the Downloads folder of ${pc}` : 'your Downloads folder'}.`
  switch (files.why) {
    case 'full':
      return send ? `${pc} has no space left for ${name}.` : `There is no space left for ${name}.`
    case 'gone':
      return `${name} is not there any more.`
    case 'changed':
      return `${name} changed in the meantime. Try it again.`
    case 'lost':
      return `The connection was lost before ${name} was complete.`
    default:
      return `${name} could not be ${send ? 'sent' : 'saved'}.`
  }
}
