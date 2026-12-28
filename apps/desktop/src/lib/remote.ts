// Everything the window asks of the native half. The contract is in
// docs/one-app.md, the messages to and from another PC are in crates/wire.

import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export const WEBSITE = 'https://berkkarabacak.github.io/nodedesk/'
export const PRIVACY = WEBSITE + 'privacy.html'

/** Why nobody is signed in here. The Google account is `full` when it has no space left. */
export type Problem = 'noInternet' | 'cancelled' | 'ended' | 'removed' | 'unavailable' | 'full' | 'failed'

export type Account = {
  /** While it is `opening`, the page of Google is open in the browser. */
  state: 'out' | 'opening' | 'in'
  email: string | null
  problem: Problem | null
}

/** What a PC said about whether it can be controlled. */
export type Here = 'yes' | 'off' | 'no'

/** Another device of the account. */
export type Device = {
  id: string
  name: string
  platform: 'windows' | 'android'
  /** Seconds since 1970. */
  used: number | null
  /** Whether it can be controlled now. Null while that is not known, and for phones. */
  here: Here | null
  /** The last answer that was proven, perhaps days ago, and when that was in seconds since 1970. */
  last: { here: Here; at: number } | null
  /** When it could be reached last, in seconds since 1970. */
  seen: number | null
}

export type Remote = {
  /** What the others call this PC. */
  name: string
  access: boolean
  online: boolean
  account: Account
  /** The one that was used last comes first. */
  devices: Device[]
  /** The list was opened just now, and not all PCs have answered yet. */
  asking: boolean
  /** The id of the device that controls this PC now. */
  connected: string | null
  /** The programs on this PC hear the microphone of that device in place of the PC's own. */
  microphone: boolean
  keepAwake: boolean
  startWithWindows: boolean
  /** Plugged in, closing the lid still puts this PC to sleep. */
  lidSleeps: boolean
}

export type Maker = 'anthropic' | 'openai' | 'google'

/** The settings of the helper of this PC. The key for the AI service stays in the native half. */
export type Helper = {
  on: boolean
  /** The id of the model that does the work. */
  model: string
  /** The AI services. `key`: there is a key for it. */
  makers: { id: Maker; key: boolean; models: { id: string; name: string }[] }[]
}

/** A newer version. It is installed as soon as nobody uses NodeDesk, unless that `failed` several times. */
export type Update = { state: 'none' | 'ready' | 'installing' | 'failed'; version: string }

export type Display = { id: number; name: string; width: number; height: number; primary: boolean }
export type Quality = 'auto' | 'saver' | 'sharp'
export type ScreenState = 'shown' | 'locked' | 'off'
/** The colours are RGBA in base64. */
export type Shape = { width: number; height: number; hotX: number; hotY: number; rgba: string }

export type Input =
  | { k: 'move'; x: number; y: number }
  | { k: 'button'; button: 'left' | 'middle' | 'right'; down: boolean }
  | { k: 'wheel'; dx: number; dy: number }
  | { k: 'key'; vk: number; down: boolean }
  | { k: 'text'; text: string }
  | { k: 'release' }

export type ToHost =
  | { t: 'needKey' }
  | { t: 'size'; width: number; height: number }
  | { t: 'display'; id: number }
  | { t: 'pause'; on: boolean }
  | { t: 'sound'; on: boolean }
  | { t: 'quality'; level: Quality }
  | { t: 'input'; event: Input }
  | { t: 'helper'; order: Order }

/** What the person wants from the helper of the other PC. `go` ends a pause. */
export type Order = { k: 'say'; text: string } | { k: 'go' } | { k: 'stop' }
export type HelperState = 'off' | 'ready' | 'working' | 'paused'
/** With `first`, nothing before this line counts any more. A `step` is what the helper does now, or what it cost. */
export type HelperLine = { first?: boolean; who: 'person' | 'helper' | 'step' | 'problem'; text: string }

/** Files that somebody copied on the other PC. It is empty when something else was copied since. */
export type Offer = {
  offer: number
  files: { name: string; size: number }[]
  /** Folders were copied too. */
  folders?: boolean
  /** There were too many. */
  more?: boolean
}

export type ToViewer =
  /** `files` is missing if the other PC cannot do anything with files. */
  | { t: 'welcome'; displays: Display[]; display: number; files?: boolean }
  | { t: 'displays'; displays: Display[]; display: number }
  | ({ t: 'files' } & Offer)
  | { t: 'screen'; state: ScreenState }
  /** A click or a key was kept away by a program that runs as administrator. `all`: nothing arrives, wherever it goes. */
  | { t: 'admin'; all?: boolean }
  | { t: 'cursor'; x: number; y: number; shown: boolean }
  | ({ t: 'cursorShape' } & Shape)
  /** It never comes from a PC that has no helper, because its NodeDesk is older. */
  | { t: 'helper'; state: HelperState }
  | ({ t: 'helperLine' } & HelperLine)

export type Why =
  | 'closed' | 'unreachable' | 'noInternet' | 'removed' | 'oldVersion' | 'off' | 'replaced' | 'endedThere'

export type Link = { state: 'connecting' | 'connected' | 'reconnecting' } | { state: 'ended'; why: Why }

/** Files go to the other PC with `send` and come from there with `save`. */
export type Job = 'send' | 'save'
export type Trouble = 'cancelled' | 'full' | 'gone' | 'changed' | 'lost' | 'failed'
/** How far the files are that somebody chose at once. */
export type Files = {
  job: Job
  /** The present one, the one that failed, or the last one. */
  name: string
  nth: number
  count: number
  /** Of all together. */
  bytes: number
  size: number
} & ({ state: 'moving' } | { state: 'done' } | { state: 'failed'; why: Trouble })

export type RemoteEvent = ({ e: 'link' } & Link) | { e: 'message'; message: ToViewer } | ({ e: 'files' } & Files)

export type Want = { width: number; height: number; fps: number; sound: boolean }

type Ask = <T>(command: string, args?: Record<string, unknown>) => Promise<T>

/** Commands can overtake each other. Those of one queue arrive in the order they were given. */
function queue(): Ask {
  let last: Promise<unknown> = Promise.resolve()
  return <T>(command: string, args?: Record<string, unknown>) => {
    const answer = last.then(() => invoke<T>(command, args))
    last = answer.catch(() => {})
    return answer
  }
}

const forThisPc = queue()
const forOtherPc = queue()
const forHelper = queue()

export const thisPc = {
  status: () => invoke<Remote>('remote_status'),
  onChange: (tell: (remote: Remote) => void) => listen<Remote>('remote-changed', event => tell(event.payload)),
  /** The others are looked for more often while somebody can see the list. */
  looking: (yes: boolean) => forThisPc<void>('remote_looking', { yes }),
  access: (on: boolean) => forThisPc<void>('remote_access', { on }),
  end: () => forThisPc<void>('remote_end'),
  settings: (keepAwake: boolean, startWithWindows: boolean) =>
    forThisPc<void>('remote_settings', { keepAwake, startWithWindows }),
  /** Keep working with the lid closed while plugged in. */
  lid: () => forThisPc<void>('remote_lid'),
}

export const update = {
  status: () => invoke<Update>('update_status'),
  onChange: (tell: (update: Update) => void) => listen<Update>('update-changed', event => tell(event.payload)),
  /** Closes NodeDesk, so this only ends if it did not work. */
  install: () => invoke<void>('update_install'),
}

export const account = {
  /** Opens the page of Google in the browser. While it is open, this shows it again. */
  signIn: () => invoke<void>('account_sign_in'),
  /** Stops waiting for the browser. */
  cancel: () => invoke<void>('account_cancel'),
  signOut: () => invoke<void>('account_sign_out'),
}

export const devices = {
  /** An empty name brings back the one that the device has by itself. */
  rename: (id: string, name: string) => invoke<void>('device_rename', { id, name }),
  remove: (id: string) => invoke<void>('device_remove', { id }),
  /** Ends a change that has no answer yet. What Google has not heard by then does not happen. */
  cancel: () => invoke<void>('device_cancel'),
}

/** Everything waits until the AI service has said whether a new key works. */
export const helper = {
  status: () => forHelper<Helper>('helper_status'),
  /** Turns it on, if the key works. */
  start: (key: string, model: string) => forHelper<void>('helper_start', { key, model }),
  settings: (on: boolean, model: string) => forHelper<void>('helper_settings', { on, model }),
  /** Deletes the key for this service, and turns the helper off if it worked with it. */
  forget: (maker: Maker) => forHelper<void>('helper_forget', { maker }),
}

/** Whether devices reach programs that run as administrator on this PC. */
export const admin = {
  status: () => invoke<boolean>('admin_status'),
  /** Windows asks the person at this PC first. */
  change: (on: boolean) => invoke<void>('admin_change', { on }),
}

export const otherPc = {
  connect: (id: string, want: Want, onEvent: (event: RemoteEvent) => void, onMedia: (record: ArrayBuffer) => void) =>
    forOtherPc<void>('computer_connect', { id, ...want, events: new Channel(onEvent), media: new Channel(onMedia) }),
  send: (message: ToHost) => forOtherPc<void>('computer_send', { message }),
  /** This picture is on the screen or was dropped. The other PC waits for it. */
  shown: (id: number) => invoke<void>('computer_shown', { id }),
  disconnect: () => forOtherPc<void>('computer_disconnect'),
  // Choosing files takes as long as the person likes, so nothing waits for these.
  pick: () => invoke<void>('computer_pick'),
  give: (paths: string[]) => invoke<void>('computer_give', { paths }),
  save: (offer: number) => invoke<void>('computer_save', { offer }),
  stop: (job: Job) => invoke<void>('computer_stop', { job }),
}

/** Errors of the native half are finished sentences. */
export const sentence = (error: unknown) =>
  typeof error === 'string' && error ? error : 'That did not work. Try again in a moment.'
