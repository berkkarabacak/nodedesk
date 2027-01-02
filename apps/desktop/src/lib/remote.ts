// Everything the window asks of the native half. The contract is in
// docs/one-app.md, the messages to and from another PC are in crates/wire.

import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { post, shared } from './handover'
import type { Known } from './session'

export const WEBSITE = 'https://berkkarabacak.github.io/nodedesk/'
export const PRIVACY = WEBSITE + 'privacy.html'

/** Why nobody is signed in here. The Google account is `full` when it has no space left. */
export type Problem = 'noInternet' | 'cancelled' | 'ended' | 'removed' | 'unavailable' | 'full' | 'leaving' | 'failed'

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
  /** The ids of the devices that control this PC now, in the order in which they came. */
  connected: string[]
  /** Whether somebody who signed in with a browser may control this PC. */
  browsers: boolean
  /** The browsers that may come in now, until this time in seconds since 1970. */
  visitors: { id: string; name: string; until: number }[]
  /** The programs on this PC hear the microphone of this one of them in place of the PC's own. */
  microphone: string | null
  keepAwake: boolean
  startWithWindows: boolean
  /** Plugged in, closing the lid still puts this PC to sleep. */
  lidSleeps: boolean
}

/** `skycua` is an AI that the person runs themselves, on a computer that they rent. */
export type Maker = 'anthropic' | 'openai' | 'google' | 'skycua'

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
  /** The loudspeakers there are off as long as this one is connected. */
  | { t: 'quiet'; on: boolean }
  /** The screens there are black as long as this one is connected. */
  | { t: 'dark'; on: boolean }
  /** Until `on` is false, it says which loudspeakers and microphones it has and how loud they are. */
  | { t: 'check'; on: boolean }
  /** All programs there use this one from now on. */
  | { t: 'choose'; kind: 'speaker' | 'microphone'; id: string }
  /** It plays two short tones. */
  | { t: 'chime' }
  /** It gets a virtual microphone. Windows may ask somebody there first. */
  | { t: 'cable' }
  | { t: 'quality'; level: Quality }
  | { t: 'input'; event: Input }
  | { t: 'clipboard'; text: string }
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

/** How far the virtual microphone of a PC is. `restart`: it is there after the next start of Windows. */
export type CableState = 'working' | 'ready' | 'restart' | 'refused' | 'failed'

/** A loudspeaker or a microphone of the other PC. `used`: by all programs that have none of their own. */
export type SoundDevice = { id: string; name: string; used: boolean }

/** `size`: null for a folder, and if nobody knows. `png`: what is in it, in base64, only for files of this PC. */
export type BoardFile = { name: string; size: number | null; folder: boolean; png: string | null }

/** What is on the clipboard that both PCs share. `here`: it was copied on this one. */
export type Board = {
  here: boolean
  /** Seconds since 1970. */
  at: number
} & (
  /** Only the beginning if there are more `letters`. */
  | { kind: 'text'; text: string; letters: number }
  /** A small one, as PNG in base64. The size is that of the large one. */
  | { kind: 'picture'; png: string | null; width: number; height: number }
  /** The first ones, and how many there are. */
  | { kind: 'files'; files: BoardFile[]; count: number }
  /** It does not go over: it is too long, or it is a password or something unknown. */
  | { kind: 'long' | 'kept' }
)

export type ToViewer =
  /**
   * `files` is missing if the other PC cannot do anything with files. With `door` they need no open screen. With `quiet`
   * it can turn its loudspeakers off, and with `dark` its screens. With `check` it says how loud its sound is, and with
   * `microphone` its programs can hear the microphone here. `cable` they could, after `cable`. With `marked` it sends
   * what is marked there.
   */
  | { t: 'welcome'; displays: Display[]; display: number; files?: boolean; door?: boolean; copied?: boolean; quiet?: boolean; dark?: boolean; check?: boolean; microphone?: boolean; cable?: boolean; marked?: boolean }
  | { t: 'displays'; displays: Display[]; display: number }
  | ({ t: 'files' } & Offer)
  | { t: 'screen'; state: ScreenState }
  /** Its screens are black now, or they are not, although somebody wanted that. */
  | { t: 'dark'; on: boolean }
  /** A click or a key was kept away by a program that runs as administrator. `all`: nothing arrives, wherever it goes. */
  | { t: 'admin'; all?: boolean }
  | { t: 'cursor'; x: number; y: number; shown: boolean }
  | ({ t: 'cursorShape' } & Shape)
  | { t: 'clipboard'; text: string }
  /** It never comes from a PC that has no helper, because its NodeDesk is older. */
  | { t: 'helper'; state: HelperState }
  | ({ t: 'helperLine' } & HelperLine)
  /** Its programs hear the microphone here now. Or they do not any more, although somebody wanted that. */
  | { t: 'microphone'; on: boolean }
  | { t: 'cable'; state: CableState }
  | { t: 'devices'; speakers: SoundDevice[]; microphones: SoundDevice[] }
  /** From 0 to 100. */
  | { t: 'levels'; speaker: number; microphone: number }
  /** Whether the other PC shares its clipboard. It says so at the beginning only if it does not. */
  | { t: 'share'; on: boolean }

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

/** Why one file or all of them did not arrive. */
export type PostWhy =
  | 'cancelled' | 'full' | 'gone' | 'changed' | 'inUse' | 'denied' | 'long' | 'many' | 'folders' | 'anew' | 'failed'

/** What was sent at once, on its way in one of the two directions. */
export type PostJob = {
  id: string
  /** This PC is the one that sends. */
  out: boolean
  /** `phone` is missing for a PC. */
  with: { id: string; name: string; phone?: boolean }
  /** `reading`: everything is there and is read again, and `bytes` is how much of it. */
  state: 'waiting' | 'looking' | 'checking' | 'moving' | 'reading'
  /** What it waits for. Null while another one is before it. `far`: for a direct way. */
  why: 'away' | 'noInternet' | 'off' | 'older' | 'far' | 'paused' | null
  /** Of the one file or folder. Null if there are several. */
  name: string | null
  /** Without folders. `nth` is the present one, and 0 before the first. */
  files: number
  nth: number
  bytes: number
  size: number
  /** Seconds. Null at the beginning and while nothing moves. */
  left: number | null
  /** No server in between. Null without a connection. */
  direct: boolean | null
}

/** A device used this PC. */
export type Visit = {
  id: string
  /** As it was called then. */
  name: string
  /** Seconds since 1970. */
  from: number
  /** Null as long as it is here, and also if nobody knows, for example after a sudden end of this PC. */
  until: number | null
  here: boolean
}

/** The same when it is over. */
export type PostPast = Pick<PostJob, 'id' | 'out' | 'with' | 'name' | 'files' | 'size'> & {
  /** Seconds since 1970. */
  at: number
  /** It is `done` also if some of the files did not arrive. */
  state: 'done' | 'failed' | 'cancelled'
  /** If it was cancelled: null for here, and `cancelled` for the other side. */
  why: PostWhy | 'removed' | 'late' | 'closed' | null
  /** So many files did not arrive. */
  failed: number
  /** The first of them. */
  first: { name: string; why: PostWhy } | null
  /** So many files were read again after they had arrived, and are the same. */
  same: number
  /** So many links to other folders were left out. */
  left: number
  /** Whether it can be tried again, and whether there is something to open. */
  again: boolean
  open: boolean
}

/** The files that need no open screen. */
export type Post = {
  jobs: PostJob[]
  /** The newest comes first. */
  past: PostPast[]
  /** The ids of PCs whose NodeDesk is too old for this. */
  older: string[]
}

/** What somebody chose on this PC. The native half keeps it. */
export type Choices = {
  /** The name of the folder for received files. Null for Downloads. */
  folder: string | null
  /** Windows says when files arrive. */
  tell: boolean
  /** Somebody closed the line about the lid. */
  lidRead: boolean
  hearRead: boolean
  /** Of every PC that is not in `pcs`. */
  quality: Quality
  sound: boolean
  /** The Windows key and Alt+Tab go to the other PC in full screen. */
  keys: boolean
  /** Fingers on this screen move the pointer. Otherwise they press what is under them. */
  touchpad: boolean
  /** What is copied here can be pasted on the other device, and the other way round. */
  clipboard: boolean
  /** The menu of files and folders in Windows has an entry for sending them. */
  menu: boolean
  /** Every PC opens in a window of its own and not as a tab. */
  windows: boolean
  /** Keys that lead to another PC, if the person has changed them: by `next`, `previous` or the id of a PC. Empty: none. */
  jumps: Record<string, string>
  /** Picture and sound of each PC for which somebody chose something, by its id. */
  pcs: Record<string, { quality: Quality; sound: boolean; silent?: boolean }>
  /** This PC has the same settings as the others of the account. Null while nobody is signed in. */
  together: boolean | null
  /** The shortcuts that the person has made on a phone. */
  mine: { name: string; keys: number[] }[]
}

/** Comes once a second. `ms`: to the other PC and back. */
/** Why everything goes through a server, as far as that is known. */
export type Detour = 'vpnHere' | 'vpnThere' | 'other'
/** `detour` comes when there is still no direct way after some seconds. */
export type Stats = { fps: number; ms: number; direct: boolean; kbps: number; detour?: Detour }
export type RemoteEvent =
  /** The other PC does not answer and may be asleep. Everybody near it is asked to wake it now. */
  | { e: 'waking' }
  /** Something else was copied on one of the two PCs. */
  | { e: 'board' }
  /** The last word for this page. The connection goes on in another window. */
  | { e: 'out' }
  /** The first word for a page that goes on with a connection: what the one before knew. */
  | { e: 'in'; known: Known }
  /** In a browser: the next picture, which the browser decoded by itself. */
  | { e: 'film'; film: HTMLVideoElement }
  | ({ e: 'link' } & Link) | { e: 'message'; message: ToViewer } | ({ e: 'files' } & Files) | ({ e: 'stats' } & Stats)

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
const forHelper = queue()

export const thisPc = {
  status: () => invoke<Remote>('remote_status'),
  onChange: (tell: (remote: Remote) => void) => listen<Remote>('remote-changed', event => tell(event.payload)),
  /** The others are looked for more often while somebody can see the list. */
  looking: (yes: boolean) => forThisPc<void>('remote_looking', { yes }),
  access: (on: boolean) => forThisPc<void>('remote_access', { on }),
  browsers: (on: boolean) => forThisPc<void>('remote_browsers', { on }),
  /** Ends the connection of this device, or of all. */
  end: (device: string | null = null) => forThisPc<void>('remote_end', { device }),
  settings: (keepAwake: boolean, startWithWindows: boolean) =>
    forThisPc<void>('remote_settings', { keepAwake, startWithWindows }),
  /** Keep working with the lid closed while plugged in. */
  lid: () => forThisPc<void>('remote_lid'),
}

export const files = {
  status: () => invoke<Post>('files_status'),
  onChange: (tell: (post: Post) => void) => listen<Post>('files-changed', event => tell(event.payload)),
  /** Windows has one window for files and another one for folders. It stays open as long as the person likes. */
  pick: (to: string, folder: boolean) => invoke<void>('files_pick', { to, folder }),
  send: (to: string, paths: string[]) => invoke<void>('files_send', { to, paths }),
  cancel: (id: string) => invoke<void>('files_cancel', { id }),
  again: (id: string) => invoke<void>('files_again', { id }),
  /** Lets it wait, or lets it go on. Only what this PC sends. */
  pause: (id: string, on: boolean) => invoke<void>('files_pause', { id, on }),
  /** Sends it also without a direct way. */
  anyway: (id: string) => invoke<void>('files_anyway', { id }),
  /** Empties the list of what is over. The files stay. */
  clear: () => invoke<void>('files_clear'),
  /** Shows what arrived with this one, or only the folder with the files from other devices. */
  open: (id: string | null = null) => invoke<void>('files_open', { id }),
  /** Saves what NodeDesk did last where received files go, and shows it there. Returns the name of the file. */
  report: (now: Date) => invoke<string>('report_save', { at: stamp(now) }),
  /** Somebody wants to quit NodeDesk while files are on their way. */
  onQuit: (ask: () => void) => listen('files-quit', () => ask()),
  quit: () => invoke<void>('files_quit'),
  /** Whether to say that files can be dropped. Only the first question ever gets a yes. */
  hint: () => invoke<boolean>('files_hint'),
}

/** A file or a folder. */
export type Item = { name: string; folder?: boolean; size: number; time: number }
export type Folder = { items: Item[]; /** Some are missing. */ more: boolean }

/** The folders of this PC and of others. A path is a list of names, and an empty one asks where one can begin. */
export const folders = {
  /** Without a device: of this PC. */
  list: (device: string | null, path: string[]) => invoke<Folder>('folders_list', { device, path }),
  /** That PC sends these things out of its folder to this one. */
  get: (device: string, path: string[], names: string[]) => invoke<void>('folders_get', { device, path, names }),
  /** That PC sends what somebody has marked there, in the window in front or on the desktop. */
  marked: (device: string) => invoke<void>('folders_marked', { device }),
  /** This PC sends these things out of its folder to that one. */
  send: (to: string, path: string[], names: string[]) => invoke<void>('folders_send', { to, path, names }),
}

/** Who used this PC. The list never leaves it. */
export const visits = {
  status: () => invoke<Visit[]>('visits_status'),
  onChange: (tell: (visits: Visit[]) => void) => listen<Visit[]>('visits-changed', event => tell(event.payload)),
  /** Those that are here stay in it. */
  clear: () => forThisPc<void>('visits_clear'),
}

export const choices = {
  status: () => invoke<Choices>('choices_status'),
  onChange: (tell: (choices: Choices) => void) => listen<Choices>('choices-changed', event => tell(event.payload)),
  /** `pcs` only needs the PCs that are different now. */
  /** Only those keys that are different now. Null: as at first. */
  change: (patch: Partial<Omit<Choices, 'folder' | 'together' | 'mine' | 'jumps'>> & { jumps?: Record<string, string | null> }) => forThisPc<void>('choices_change', { patch }),
  /** Asks for another folder in a window of Windows. */
  folder: () => invoke<void>('choices_folder'),
  together: (on: boolean) => forThisPc<void>('choices_together', { on }),
}

export const update = {
  status: () => invoke<Update>('update_status'),
  onChange: (tell: (update: Update) => void) => listen<Update>('update-changed', event => tell(event.payload)),
  /** Looks for a newer version now, and fetches it. */
  look: () => invoke<Update>('update_look'),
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
  /** Not null if nobody has decided yet and Windows would ask now. It says so only once: about this and the lock screen, about the lock screen alone, or about a newer part for a closed lid. */
  first: () => invoke<'both' | 'lock' | 'lid' | null>('admin_first'),
  /** Turns on what `first` said, with one approval. */
  all: (both: boolean) => invoke<void>('admin_all', { both }),
}

/** Whether devices reach the lock screen of this PC, and the sign-in screen after a restart. */
export const guard = {
  status: () => invoke<boolean>('guard_status'),
  /** Windows asks the person at this PC first. */
  change: (on: boolean) => invoke<void>('guard_change', { on }),
}

/** The virtual microphone of this PC, for the voices from other devices. */
export const cable = {
  /** `none`: there is none, and NodeDesk cannot set one up. */
  status: () => invoke<'there' | 'possible' | 'none'>('cable_status'),
  /** Windows asks the person at this PC first. */
  setUp: () => invoke<void>('cable_set_up'),
}

/** The PC in this tab. What concerns it waits for nothing that another PC does. */
export function pcIn(tab: number) {
  const ask = queue()
  /** How many of them have no answer yet. */
  let waiting = 0
  const forOtherPc = <T>(command: string, args: Record<string, unknown>) => {
    waiting++
    return ask<T>(command, args).finally(() => { waiting-- })
  }
  let end = () => {}
  return {
    /** A record of `onMedia` is only there until it returns. */
    connect(id: string, want: Want, onEvent: (event: RemoteEvent) => void, onMedia: (record: ArrayBuffer) => void) {
      const media = new Channel(onMedia)
      end()
      end = shared(media.id, onMedia)
      return forOtherPc<void>('computer_connect', { tab, id, ...want, events: new Channel(onEvent), media })
    },
    async send(message: ToHost) {
      // Nothing overtakes what still waits, for example the connection.
      if (waiting || !post({ tab, message })) await forOtherPc<void>('computer_send', { tab, message })
    },
    /** This picture is on the screen or was dropped. The other PC waits for it. */
    async shown(id: number) {
      if (!post({ tab, shown: id })) await invoke<void>('computer_shown', { tab, id })
    },
    /** Goes on with the connection that another window has let go of. False if there is none. */
    take(onEvent: (event: RemoteEvent) => void, onMedia: (record: ArrayBuffer) => void) {
      const media = new Channel(onMedia)
      end()
      end = shared(media.id, onMedia)
      return forOtherPc<boolean>('computer_take', { tab, events: new Channel(onEvent), media })
    },
    /** This page lets go of it. `out` is its last event then. False if there is no connection. */
    out: () => forOtherPc<boolean>('computer_out', { tab }),
    /** Another window goes on with it and with what this page knows, or without that begins again. */
    hand(known: Known | null, pulled: boolean) {
      end()
      return forOtherPc<void>('computer_hand', { tab, known, pulled })
    },
    disconnect() {
      end()
      return forOtherPc<void>('computer_disconnect', { tab })
    },
    // Choosing files takes as long as the person likes, so nothing waits for these.
    pick: () => invoke<void>('computer_pick', { tab }),
    give: (paths: string[]) => invoke<void>('computer_give', { tab, paths }),
    save: (offer: number) => invoke<void>('computer_save', { tab, offer }),
    stop: (job: Job) => invoke<void>('computer_stop', { tab, job }),
    /** Its programs hear the microphone here, with so many samples per second, or with null not any more. */
    speak: (rate: number | null) => forOtherPc<void>('computer_speak', { tab, rate }),
    /** What the microphone here hears. */
    say: (samples: Int16Array) => invoke<boolean>('computer_words', new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength), { headers: { tab: String(tab) } }),
    /** Null if nothing was copied while it was open. */
    board: () => invoke<Board | null>('computer_board', { tab }),
    /** Saves a picture of the other screen, as PNG, where received files go. Returns the name of the file. */
    keep: (picture: ArrayBuffer, now: Date) => invoke<string>('computer_picture', picture, { headers: { tab: String(tab), at: stamp(now) } }),
  }
}

export type OtherPc = ReturnType<typeof pcIn>

/** The window with the tabs shows this one now, or with zero none that shows a PC. */
export const inFront = (tab: number) => invoke<void>('computer_front', { tab })
/** The person goes on with this one, in whichever window. Only that PC shares the clipboard and hears the microphone. */
export const onFront = (tell: (tab: number) => void) => listen<number>('computer-front', event => tell(event.payload))

/** A PC that another window has shown until now, or that has this window. `handed`: its connection goes on. Without a number it is only to be opened. */
export type Handed = { tab: number; id: string; name: string; handed: boolean }

/** The windows that show only one PC. */
export const windows = {
  /** Which PC this window belongs to. Only the one with the tabs has none, and it knows that without asking. */
  own: () => getCurrentWindow().label !== 'main',
  about: () => invoke<Handed | null>('window_about'),
  /** Opens one for this PC, or brings the one to the front that it has. */
  open: ({ id, name }: { id: string; name: string }) => invoke<void>('computer_window', { id, name }),
  /** The ids of the PCs that have one. */
  apart: () => invoke<string[]>('computers_apart'),
  onApart: (tell: (ids: string[]) => void) => listen<string[]>('computers-apart', event => tell(event.payload)),
  /** The PCs that become tabs now. */
  back: () => invoke<Handed[]>('computers_back'),
  onBack: (tell: () => void) => listen('computers-back', () => tell()),
  /** The window with the start page and the tabs. */
  home: () => invoke<void>('window_home'),
  /** To this PC from a window of its own: to its window or its tab. If it is not open, it is opened. */
  go: ({ id, name }: { id: string; name: string }) => invoke<void>('window_go', { id, name }),
  /** To the next one (1) or the one before (-1). */
  step: (by: 1 | -1) => invoke<void>('window_step', { by }),
  /** Somebody comes from another window with these keys. */
  onStep: (tell: (by: 1 | -1) => void) => listen<1 | -1>('window-step', event => tell(event.payload)),
  close: () => getCurrentWindow().close(),
}

/** For the name of a file, so that names stand in the order of time. */
function stamp(now: Date): string {
  const two = (value: number) => String(value).padStart(2, '0')
  const day = [now.getFullYear(), now.getMonth() + 1, now.getDate()].map(two).join('-')
  return `${day} ${[now.getHours(), now.getMinutes(), now.getSeconds()].map(two).join('.')}`
}

/** Errors of the native half are finished sentences. */
export const sentence = (error: unknown) =>
  typeof error === 'string' && error ? error : 'That did not work. Try again in a moment.'
