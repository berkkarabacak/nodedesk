// The sentences of docs/one-app.md, so that the phone and the PC say the same.

import {
  WEBSITE, type Account, type Board, type Detour, type Device, type Files, type HelperLine, type HelperState, type Link, type Offer, type PostJob, type PostPast,
  type PostWhy, type Quality, type Remote, type ScreenState, type Visit, type Why,
} from './remote'
import type { Speed } from './speed'
import type { Going } from './tabs'
import type { Zoom } from './zoom'

const DAY = 86_400_000
export const DOWNLOADS = 'Downloads'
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
    case 'leaving':
      return ['You are signed out', 'This PC stays in your list of devices until it has internet again.']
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

/** `ring`: that was so some time ago. `asking`: nobody knows, and it is being asked. */
export type Light = 'on' | 'warn' | 'ring' | 'asking'
/** What else the page knows about a device. `job`: files that go there or come from there. */
export type Around = { connected?: boolean; added?: boolean; asking?: boolean; offline?: boolean; older?: boolean; job?: PostJob }

/**
 * Whether a device is there, as far as this PC knows now. Without internet, silence says nothing about the others,
 * but an answer still does. A device that files go to or come from is there, whatever was known before.
 */
export function answer({ here }: Device, { offline, job }: Around = {}): Device['here'] {
  if (job?.state === 'moving' && here !== 'off') return 'yes'
  return offline && here === 'no' ? null : here
}

/** The dot and the words on the card of a device. A phone that is not connected has no dot, because nobody asks it. */
export function standing(device: Device, around: Around = {}, now = Date.now()): [Light | undefined, string] {
  const { connected, added, asking, offline, older, job } = around
  const here = answer(device, around)
  const light = connected || here === 'yes' ? 'on' : device.platform !== 'windows' ? undefined
    : here === 'off' ? 'warn' : here === null && asking ? 'asking' : 'ring'
  if (added) return [light, 'Added just now']
  if (connected) return [light, 'Connected to this PC now']
  if (here === 'yes' && job?.state === 'moving') return [light, `Online · ${job.out ? 'sending' : 'receiving'} ${counted(job)}`]
  if (here === 'yes' && older) return [light, 'Online, NodeDesk there is older']
  return [light, whereabouts({ ...device, here }, false, offline, now)]
}

/** Why files cannot go to this device now. Null if they can, or if they wait there until they can. */
export function grey(device: Device, around: Around = {}): string | null {
  // Nobody asks a phone whether it is there. Files wait until somebody opens NodeDesk on it.
  if (device.platform !== 'windows') return null
  const here = answer(device, around)
  if (here === 'no') return `${device.name} is not there at the moment.`
  if (here === 'off') return ended('off', device.name)
  return around.older ? `NodeDesk on ${device.name} is older. It updates itself.` : null
}

/** What a device or a browser that is connected to this PC is called. It may have been removed a moment ago. */
export const guest = ({ devices, visitors }: Pick<Remote, 'devices' | 'visitors'>, id: string) =>
  [...devices, ...visitors].find(one => one.id === id)?.name ?? 'A device'

/** The row of this PC: a title, a line below it, and what stands beside the switch. That is null while a device is connected. */
export function reachable(remote: Remote, offline = false): [title: string, text: string, beside: string | null] {
  const { name, access, connected, microphone } = remote
  const guests = connected.map(id => guest(remote, id))
  if (guests.length === 1) {
    return microphone
      ? [`${guests[0]} is connected to this PC, its microphone is on`, "Programs on this PC hear it in place of the PC's own microphone.", null]
      : [`${guests[0]} is connected to this PC`, 'It sees this screen and can use the pointer and the keyboard.', null]
  }
  if (guests.length) {
    const all = `${guests.slice(0, -1).join(', ')} and ${guests.at(-1)}`
    const text = microphone ? `Programs on this PC hear the microphone of ${guest(remote, microphone)}.`
      : guests.length > 2 ? all : 'They see this screen and can use the pointer and the keyboard.'
    return [guests.length > 2 ? `${guests.length} devices are connected to this PC` : `${all} are connected to this PC`, text, null]
  }
  if (!access) return ['This PC', 'No device can connect to this PC or send files to it.', 'Connections are off']
  return ['This PC', `Your devices see it as “${name}”.`, offline ? 'No internet connection' : 'Your devices can connect']
}

/** Where to get NodeDesk, as somebody types it on another device. */
export const PLACE = WEBSITE.replace(/^https:\/\/|\/$/g, '')
export const COMPUTERS = 'Computers'
export const FIND = 'Find a device'
export const EXIT = 'Exit full screen'

/** The tab of the start page. */
export const HOME = 'Home'
/** The button beside the tabs, and what its list says. */
/** For the menu of a tab, and for the bar of a PC. */
export const OWN_WINDOW = 'Open in its own window'
export const BACK_TO_TABS = 'Put back into the tabs'
export const WINDOWS = ['Open each PC in its own window', 'Good for going from one to another with Alt+Tab. Otherwise they open as tabs.'] as const
export const MORE_PCS = 'Open another PC'
export const LOOKING = 'Looking for your PCs…'
export const NO_MORE_PCS = 'No other PC is online.'
export const ALL_DEVICES = 'All devices'
/** What a tab says about its connection beside the name of the PC. Nothing if all is well. */
export const goings: Record<Going, string> = { busy: 'connecting', on: '', over: 'not connected' }

/** What to do at the first start. */
export const first: Notice[] = [
  ['This PC', 'Sign in here. Your browser opens for it.'],
  ['Your phone or another PC', `Open ${PLACE} there and sign in too.`],
]
/** What to do when there is no other device yet, and what happens then. */
export const second = (email: string): Notice[] => [
  ['Install NodeDesk on your phone or on another PC', `Open ${PLACE} there.`],
  ['Sign in there with the same account', email],
]
export const ADD_PC = 'Add a computer'
export const APPEARS = 'The other device appears here by itself.'

export const SAVE_IN = 'Save received files in'
export const TELL: Notice = ['Tell me when files arrive', 'A message of Windows says who sent them. A click on it opens the folder.']
export const LID: Notice = ['Stay on with the lid closed', 'Now this PC sleeps when you close the lid, and your devices cannot reach it.']
/** On files and folders in Windows. */
export const MENU: Notice = ['Send files with a right-click', 'The menu of files and folders gets an entry for your other devices. Windows 11 shows it under Show more options.']
/** Also for what comes from there, in both directions. */
export const SHARE: Notice = [
  'Share the clipboard',
  'Text and pictures that you copy can be pasted on the other device while it is connected, and files on another PC. What a password manager copies always stays where it is.',
]
/** What somebody can choose for the picture of another PC. */
export const PICTURES: [Quality, string][] = [['auto', 'Automatic'], ['saver', 'Less data'], ['sharp', 'Sharpest']]
/** The numbers are for each pixel of the other screen. */
export const SIZES: [Zoom, string][] = [['fit', 'Whole picture'], ['1', 'Original'], ['1.5', '150 %'], ['2', '200 %']]
/** Keys that Windows here would take for itself: what they do, how they are called, and their numbers. */
export const KEYS: [name: string, keys: string, vks: readonly number[]][] = [
  ['Start menu', 'Windows key', [0x5b]],
  ['Last window', 'Alt + Tab', [0x12, 0x09]],
  ['All windows', 'Windows + Tab', [0x5b, 0x09]],
  ['Show the desktop', 'Windows + D', [0x5b, 0x44]],
  ['Task manager', 'Ctrl + Shift + Esc', [0x11, 0x10, 0x1b]],
]
/** How a key of Windows is called, by its number. */
export function vkName(vk: number): string {
  const named: Record<number, string> = {
    8: 'Backspace', 9: 'Tab', 13: 'Enter', 16: 'Shift', 17: 'Ctrl', 18: 'Alt', 19: 'Pause', 27: 'Esc', 32: 'Space', 33: 'Page Up', 34: 'Page Down', 35: 'End',
    36: 'Home', 37: 'Left', 38: 'Up', 39: 'Right', 40: 'Down', 44: 'Print', 45: 'Insert', 46: 'Delete', 91: 'Win', 187: 'Plus', 188: 'Comma', 189: 'Minus', 190: 'Point',
  }
  return named[vk] ?? (vk >= 112 && vk <= 135 ? `F${vk - 111}` : String.fromCharCode(vk))
}
/** How what is sent gets to the other PC. Null while nobody knows yet. */
export type Road = 'direct' | Detour | null
export const road = (way: Exclude<Road, null>, pc: string): string => {
  if (way === 'direct') return `Directly connected to ${pc}.`
  const why = { vpnHere: ' This device uses a VPN, which may be the reason.', vpnThere: ` ${pc} uses a VPN, which may be the reason.`, other: '' }[way]
  return `No direct way to ${pc}. Everything goes through a server on the internet and takes longer.${why}`
}

export const SPEEDS: Record<Exclude<Speed, 'good'>, string> = { slow: 'Slow connection', verySlow: 'Very slow connection' }
export const UPDATES = 'NodeDesk updates itself.'
export const LOOKS = 'NodeDesk looks for a newer version. If there is one, it is loaded now, and that can take a few minutes.'
export const NEWEST = 'This is the newest version.'
export const SAVE_PICTURE = 'Save a picture'
export const silent = (pc: string): Notice => ['Silent there', `The loudspeakers of ${pc} are off while you are connected.`]
export const dark = (pc: string): Notice => ['Black screen there', `Nobody near ${pc} can see what you do. Any key on its keyboard shows its screen again.`]
/** Its screen can be seen there, although the person here wants it black. */
export const lit = (pc: string, was: boolean) => was
  ? `The screen of ${pc} can be seen there again. Somebody pressed a key, or Windows shows its lock screen.`
  : `${pc} cannot make its screen black right now.`
/** `folder` is where this PC saves files. */
export const pictureSaved = (name: string, folder = DOWNLOADS) => `${name} is in your ${folder} folder.`

/** The account keeps the settings. */
export const TOGETHER: Notice = [
  'Same settings on all devices',
  'Your settings and shortcuts are kept in your Google account. Microphone, sound, clipboard and who may connect stay as they are on each device.',
]
/** What NodeDesk did last, for somebody who looks for a fault. */
export const REPORT: Notice = ['Save a report', 'What NodeDesk did last, if something does not work. Without names, addresses or anything you typed. It stays on this PC.']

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
export function news(link: Link, screen: ScreenState, seen: boolean, pc: string, waking = false): string | null {
  if (link.state === 'ended' && link.why === 'unreachable' && waking) {
    return `${pc} does not answer, and NodeDesk could not wake it up. Somebody has to turn it on there.`
  }
  if (link.state === 'ended') return ended(link.why, pc)
  if (link.state === 'reconnecting') return 'The connection was lost. Trying again…'
  if (link.state === 'connected') {
    if (screen === 'locked') return `${pc} is locked or Windows asks for permission. Only someone at the PC can continue here. You can change that in NodeDesk on the PC, under Settings.`
    if (screen === 'off') return `${pc} has no screen to show right now. If it is a laptop with a closed lid, open the lid or connect a monitor. Trying again…`
    if (seen) return null
  }
  if (waking) return `${pc} seems to be asleep. Waking it up, which can take a minute…`
  return `Connecting to ${pc}…`
}

/** Why a click or a key did not arrive. `all`: nothing arrives, wherever it goes. */
export const refused = (all = false) => all
  ? 'Windows does not let NodeDesk click or type while a program that runs as administrator is in front. Someone at the PC has to close it.'
  : 'Windows does not let NodeDesk click or type in this window, because its program runs as administrator. You can change that in NodeDesk on the PC, under Settings.'

/** What is copied does not go over, because somebody wanted it so at the PC. */
export const apart = (pc: string) => `${pc} does not share its clipboard. You can change that in NodeDesk on the PC, under Settings.`

/** The microphone for voices from other devices, in the settings of this PC. */
export const CABLE: Notice = ['Microphone for your devices', 'Programs on this PC can hear your phone and your other PCs with it.']
export const CABLE_POSSIBLE = 'Programs on this PC can then hear your phone and your other PCs. Windows asks for your approval.'
/** On the first page, until somebody closes it: before and after. */
export const HEAR = ['Programs on this PC cannot hear your phone yet. NodeDesk can set that up, and Windows asks for your approval.', 'Programs on this PC can hear your phone now.'] as const
/** In the settings, and on the first page, once, while Windows asks about it. */
export const ADMIN = {
  hint: 'For windows such as the Task Manager or a terminal with all rights. Windows asks for your approval here. While a device is connected, other programs in your Windows account could misuse it to get the same rights.',
  asking: {
    both: 'Windows asks for your approval, so that your devices can use this PC as if you sat in front of it: also when it is locked, and also programs that run as administrator.',
    lock: 'Windows asks for your approval, so that your devices can use this PC also when it is locked.',
    lid: 'Windows asks for your approval, so that your devices get a fast picture of this PC also with the lid closed.',
  },
  refused: 'Nothing has changed for your devices. You can turn that on in the settings.',
}
/** The lock screen of this PC, in the settings. */
export const GUARD: Notice = [
  'Reach this PC when it is locked',
  'Your devices can then unlock it, and sign in after a restart. With the lid closed, they get a fast picture from a virtual screen. Windows asks for your approval here. NodeDesk adds a small service to Windows for it, which keeps what this PC needs to be in your account.',
]
/** A browser on any computer may control this PC, in the settings. */
export const BROWSERS: Notice = [
  'Allow control from a browser',
  'You can then use this PC on a computer without NodeDesk: open berkkarabacak.github.io/nodedesk/control there and sign in with the same Google account. Each time it lasts an hour at most. A browser gets no files, and it cannot unlock this PC.',
]
/** Its licence asks for these words, so it is the only other product that is named. */
export const CABLE_FROM = ['NodeDesk brings VB-CABLE by VB-Audio for it, a donationware. All participations are welcome:', 'www.vb-cable.com'] as const // names-ok: its licence asks for it

/** In the settings. */
export const MICROPHONE_DEFAULT: Notice = [
  'Use my microphone on PCs I open',
  'Programs there hear you, as if you sat in front of them. You can turn it off for one PC in its sound panel.',
]

/** For the sound of both PCs. */
export const sounds = (pc: string) => ({
  hear: `Hear ${pc} here`,
  speakerThere: `Speakers on ${pc}`,
  test: `It plays on ${pc}. You should hear it here.`,
  speak: `Use my microphone on ${pc}`,
  microphoneThere: `Microphone on ${pc}`,
  mine: `Programs on ${pc} hear your microphone now.`,
  deaf: `Programs on ${pc} cannot hear you.`,
  possible: `Programs on ${pc} cannot hear you yet. NodeDesk can set that up now.`,
  setUp: 'Set up the microphone',
  cabling: {
    working: `Setting up the microphone. If Windows asks on ${pc}, somebody there has to choose Yes.`,
    restart: `The microphone is there after the next restart of ${pc}.`,
    refused: `Nobody chose Yes on ${pc}, so nothing has changed.`,
    failed: `The microphone could not be set up on ${pc}.`,
  },
  problems: {
    refused: 'Windows does not let NodeDesk use the microphone. Allow it in the Windows settings, under Privacy & security.',
    none: 'This PC has no microphone. Plug one in, and it is used at once.',
    failed: 'The microphone does not work right now. Another program may be using it.',
  },
})
export const OLD_SOUND = (pc: string) => `NodeDesk on ${pc} is older. Update it there to see and choose its devices.`
/** Its programs do not hear the microphone here any more. */
export const unheard = (pc: string) => `${pc} does not hear your microphone any more. Turn it on again under Sound.`

/** For what is on the shared clipboard. `here`: it was copied on this PC. */
export const boards = (pc: string, here: boolean) => ({
  from: here ? 'Copied on this PC' : `Copied on ${pc}`,
  none: 'Copy something on one of the two PCs',
  kinds: 'Text, pictures and files can be pasted on the other one.',
  long: `This text is too long, so it cannot be pasted on ${pc}.`,
  kept: `What you copied last stays on this PC. It is a password or something that NodeDesk does not know.`,
})

/** What it is, for the line below where it comes from. */
export function boarded(board: Board, now = Date.now()): string {
  const { format } = new Intl.NumberFormat('en-GB')
  const what = () => {
    switch (board.kind) {
      case 'text':
        return ['Text', board.letters === 1 ? '1 character' : `${format(board.letters)} characters`]
      case 'picture':
        return ['Picture', ...(board.width ? [`${board.width} × ${board.height}`] : [])]
      case 'files': {
        const { files, count } = board
        const sizes = files.map(({ size }) => size)
        const known = files.length === count && sizes.every(size => size !== null)
        const folders = files.length === count && files.every(({ folder }) => folder)
        const noun = folders ? 'folder' : files.some(({ folder }) => folder) ? 'item' : 'file'
        return [`${format(count)} ${noun}${count === 1 ? '' : 's'}`, ...(known ? [amount(sizes.reduce<number>((sum, size) => sum + size!, 0))] : [])]
      }
      default:
        return []
    }
  }
  return [...what(), ago(board.at, now)].join(' · ')
}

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

export const NO_VISITS = 'No device has used this PC yet.'
export const STAYS_HERE = 'These devices used this PC. The list stays on this PC and ends after 100 lines.'

/** When a device used this PC, and for how long. */
export function visited({ from, until, here }: Visit, now = Date.now()): string {
  const begun = from * 1000
  const days = Math.round((midnight(now) - midnight(begun)) / DAY)
  const year = new Date(begun).getFullYear() === new Date(now).getFullYear() ? undefined : 'numeric'
  const day = days <= 0 ? 'Today' : days === 1 ? 'Yesterday' : new Date(begun).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year })
  const time = new Date(begun).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })
  if (here) return `Connected now, since ${days <= 0 ? '' : `${days === 1 ? 'yesterday' : day}, `}${time}`
  if (until === null) return `${day}, ${time}`
  const minutes = Math.floor((until - from) / 60)
  const hours = Math.round(minutes / 60)
  const long = minutes < 1 ? 'less than a minute' : minutes === 1 ? 'a minute' : minutes < 60 ? `${minutes} minutes` : hours === 1 ? 'an hour' : `${hours} hours`
  return `${day}, ${time}, for ${long}`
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

/** Where files from other devices are. `folder` is the name of another one that somebody chose. */
export const received = (folder = DOWNLOADS) => `Files you receive are in ${folder}.`
export const RECEIVED = received()
export const openFolder = (folder = DOWNLOADS) => `Open ${folder}`
/** Said once, because nothing on the page of another PC shows it. */
export const DROP = 'You can drop files here to send them.'

const FOLDERS = 'Folders do not work yet. Pack them into a zip file first.'

/** What the other PC offers, and what is missing in it. The first is null if there are only folders. */
export function offered({ files, folders, more }: Offer): [string | null, string | null] {
  const size = amount(files.reduce((sum, file) => sum + file.size, 0))
  const what = files.length === 1 ? `${files[0].name}, ${size}` : `${files.length} files, ${size}`
  return [files.length ? what : null, folders ? FOLDERS : more ? `Only the first ${files.length} files.` : null]
}

/** What happens with files, or how it ended. `folder` is where this PC saves them. */
export function progress(files: Files, pc: string, folder = DOWNLOADS): string {
  const { job, name, nth, count } = files
  const send = job === 'send'
  if (files.state === 'moving') return `${send ? 'Sending' : 'Saving'} ${count > 1 ? `file ${nth} of ${count}` : name}…`
  if (files.state === 'done') return `${count > 1 ? `${count} files are` : `${name} is`} in ${send ? `the Downloads folder of ${pc}` : `your ${folder} folder`}.`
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

// Files that need no open screen.

type Sent = Pick<PostJob, 'out' | 'with' | 'name' | 'files'>

/** The name of the one file or folder. While NodeDesk still looks through folders, it may not know how many files there are. */
export const what = ({ name, files }: Sent) => name ?? (files === 1 ? '1 file' : files ? `${files} files` : 'files')
/** Behind the name, because a long name is cut there and this is not. */
export const toward = ({ out, with: { name } }: Sent) => `${out ? 'to' : 'from'} ${name}`
const whole = (sent: Sent) => (sent.name === null && !sent.files ? `Files ${toward(sent)}` : `${what(sent)} ${toward(sent)}`)

const counted = ({ nth, files }: PostJob) => (files > 1 ? `${Math.max(nth, 1)} of ${files} files` : '1 file')

/** `seconds` that something still needs. */
export function timeLeft(seconds: number): string {
  const minutes = Math.floor(seconds / 60)
  if (minutes < 1) return 'less than a minute left'
  if (minutes < 60) return minutes === 1 ? 'a minute left' : `${minutes} minutes left`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return hours === 1 ? 'an hour left' : `${hours} hours left`
  return 'more than a day left'
}

function waiting({ why, with: { name, phone } }: PostJob): string {
  switch (why) {
    case 'noInternet':
      return 'This PC has no internet connection. It goes on by itself.'
    case 'off':
      if (phone) return `${name} cannot take files. It needs Android 11 or newer.`
      return `Connections are turned off on ${name}. It goes on when they are on again.`
    case 'older':
      if (phone) return `NodeDesk on ${name} is older. Update it there, and then it goes on.`
      return `NodeDesk on ${name} is older. It updates itself, and then it goes on.`
    case 'far':
      return `Waiting for a direct way to ${name}. Every other way is slow.`
    default:
      return phone ? `Open NodeDesk on ${name}, and then it goes on.` : `Waiting for ${name}. It goes on by itself.`
  }
}

/** What waits behind the one that moves. */
export const next = (job: PostJob) => `Next: ${what(job)} ${toward(job)}`

/** Somebody wants it to wait. */
const paused = (job: PostJob) => `Paused: ${whole(job)}`

/** So many have no line of their own. */
export const more = (count: number) => `and ${count} more`

/** Files on their way, in two lines. `behind` is what comes after them. */
export function underway(job: PostJob, behind?: PostJob): Notice {
  const { state, why, out, name, nth, bytes, size, left, direct, with: { name: pc } } = job
  const much = size ? `${amount(bytes)} of ${amount(size)}` : ''
  if (state === 'looking') return [whole(job), `Looking through the files for ${pc}…`]
  if (state === 'checking') return [whole(job), `Checking what ${pc} has already…`]
  if (why === 'paused') return [paused(job), much]
  if (state === 'waiting') return why ? [whole(job), waiting(job)] : [next(job), much]
  const title = state === 'moving' && name === null && job.files > 1 && nth ? `${counted(job)} ${toward(job)}` : whole(job)
  const timed = left === null ? title : `${title}, ${timeLeft(left)}`
  if (state === 'reading') return [timed, `Everything is ${out ? `there. ${pc}` : 'here. This PC'} reads it again to be sure.`]
  return [
    timed,
    direct === false ? 'This can take longer, there is no direct way between the devices.' : behind ? next(behind) : much,
  ]
}

/** Why `name` did not arrive, or everything. */
function reason({ out, with: { name: pc } }: PostPast, why: PostWhy | PostPast['why'], name: string): string {
  switch (why) {
    case 'full':
      return `${out ? pc : 'This PC'} does not have enough free space.`
    case 'gone':
      return `${name} is not there any more.`
    case 'changed':
      return `${name} was changed while it was on its way. Try it again.`
    case 'inUse':
      return `${name} is open in another program. Close it there and try again.`
    case 'denied':
      return `NodeDesk has no access to ${name}.`
    case 'long':
      return `The name ${name} is too long, or it lies in too many folders.`
    case 'many':
      return 'These are too many files at once. Send the folders one by one, or pack them into a zip file.'
    case 'folders':
      return `Folders cannot go to ${pc} yet.`
    case 'removed':
      return `${pc} does not know this PC. Check that both are signed in with the same Google account.`
    case 'late':
      return `${pc} was not there for 7 days.`
    default:
      return `${name} could not be ${out ? 'sent' : 'saved'}.`
  }
}

/** The sentence `good` if everything arrived, otherwise what did not. */
function result(past: PostPast, good: string): string {
  const { state, why, out, files, failed, first, left } = past
  if (state === 'failed') return reason(past, why ?? first?.why ?? 'failed', first?.name ?? what(past))
  const said = failed ? [`${failed} of ${files} files ${out ? 'were not sent' : 'did not arrive'}.`] : [good]
  if (failed && first) said.push(reason(past, first.why, first.name))
  if (left) said.push(left === 1 ? 'A link to another folder was left out.' : `${left} links to other folders were left out.`)
  return said.join(' ')
}

/** Everything was read again from the disk and is as it was sent. */
const checked = ({ files, failed, same }: PostPast) => same > 0 && same === files - failed

function readAgain(past: PostPast): string {
  if (checked(past)) return ' Read again, everything is the same.'
  return past.same ? ` ${past.same} of ${past.files} read again, all the same.` : ''
}

/** How it ended, in two lines, for the moment after it. */
export function finished(past: PostPast, folder = DOWNLOADS, now = Date.now()): Notice {
  const { state, out, name, files } = past
  if (state === 'cancelled') return [whole(past), told(past, folder, now)]
  if (state === 'failed') return [out ? `${what(past)} did not get ${toward(past)}` : whole(past), result(past, '')]
  const are = name !== null || files === 1 ? 'It is' : 'They are'
  return [whole(past), result(past, `${are} in ${out ? 'the Downloads folder there' : `your ${folder} folder`}.${readAgain(past)}`)]
}

/** The second line in the list of what was sent and received. */
export function told(past: PostPast, folder = DOWNLOADS, now = Date.now()): string {
  const { state, why, out, with: { name: pc }, at, size, left } = past
  const when = ago(at, now)
  if (state === 'cancelled') return `Cancelled${why === 'cancelled' ? ` on ${pc}` : ''}, ${when}`
  return result(past, `In ${out ? `Downloads on ${pc}` : folder}, ${when} · ${amount(size)}${checked(past) ? ' · checked' : ''}${left ? '.' : ''}`)
}

/** What choosing files says. `inside`: in the window of the other PC, where nothing else says how to get a file from there. */
export const sending = (pc: string, inside = false, phone = false): [title: string, text: string, more: string | null] => [
  `Send to ${pc}`,
  `Choose files or a whole folder. You can also drop them on the ${inside ? 'picture' : 'name of a device'}.`,
  phone ? PHONE : inside ? `To get a file from ${pc}, copy it there. NodeDesk then offers to save it here.` : null,
]
/** While files are held over the window. */
export const HERE = 'Let go to send'
export const letGo = (pc: string) => `Let go to send the files to ${pc}.`
export const BESIDE = 'Let go and choose a device.'
export const LAND = 'They land in the Downloads folder there.'
/** After files were dropped beside the devices. */
/** The button for what is marked on the other PC. What goes wrong is said by the native half. */
export const GET: Notice = ['Get files', 'What is marked there comes to this PC.']
/** The page with the folders of two PCs. What goes wrong there is said by the native half. */
export const sides = {
  button: (pc: string) => `Folders of ${pc}`,
  top: 'Choose files or folders on one side and copy them to the other. Nothing gets deleted.',
  empty: 'This folder is empty.',
  more: 'Only the first 5,000 are shown.',
  closed: 'Connections to this PC are off, so nothing can come in. Turn them on in the settings.',
}
const places: Record<string, string> = {
  desktop: 'Desktop', documents: 'Documents', downloads: DOWNLOADS, pictures: 'Pictures', music: 'Music', videos: 'Videos',
}
/** The name of a folder. Only the first one of a path has a name that nobody gave it. */
export const place = (name: string, nth: number) => (nth ? name : places[name] ?? `Disk ${name}`)

export const WHICH = 'Send to which device?'
export const NONE = 'None of your PCs is there at the moment.'
export const PHONE = 'Open NodeDesk on the phone. The files go as soon as it is open.'
export const copied = (pc: string) => `Copied on ${pc}. Save it on this PC?`
export const quitting: Notice = ['Quit NodeDesk?', 'Files are still on their way. They go on when NodeDesk is open again.']

/** Beside the title: how many PCs are there. */
export const there = (count: number, asking: boolean) => (count ? `${count} online` : asking ? 'Looking…' : 'None online')
/** The row with what has no card. A phone is no computer. */
export const others = (devices: Pick<Device, 'platform'>[]) =>
  devices.some(({ platform }) => platform !== 'windows') ? 'Other devices' : 'Other computers'

/** One or two letters for the account, out of its address. */
export function initials(email: string | null): string {
  const parts = (email ?? '').split('@')[0].split(/[^\p{L}\p{N}]+/u).filter(Boolean)
  return parts.slice(0, 2).map(part => [...part][0]).join('').toLocaleUpperCase()
}
