// A pretended native half, for tests and for looking at the window in a
// browser: "npm run dev", then for example http://localhost:1420/?pc=failed or
// http://localhost:1420/?then=added. Everything that can be asked for is in
// `states`, `later`, `posts`, `ends` and `start`. No build contains this folder.

import type { Channel } from '@tauri-apps/api/core'
import { emit } from '@tauri-apps/api/event'
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import type { Board,
  Account, Choices, Device, Folder, Helper, Here, Item, Job, Maker, Post, PostJob, PostPast, PostWhy, Problem, Remote, RemoteEvent, ToHost, Update, Visit, Want,
} from '../lib/remote'

const daysAgo = (days: number) => Math.round(Date.now() / 1000 - days * 86_400)

/** What a PC says now, and since when that is so. */
const says = (here: Here, seen: number | null = daysAgo(0)): Pick<Device, 'here' | 'last' | 'seen'> => ({ here, last: { here, at: daysAgo(0) }, seen })
/** Of a phone, or of a PC that has never answered. */
const unknown = { here: null, last: null, seen: null }

const [office, phone, living, laptop]: Device[] = [
  { id: 'office', name: 'Office PC', platform: 'windows', used: daysAgo(0), ...says('yes') },
  { id: 'phone', name: 'My phone', platform: 'android', used: daysAgo(0), ...unknown },
  { id: 'living', name: 'Living room', platform: 'windows', used: daysAgo(12), ...says('no', daysAgo(1)) },
  { id: 'laptop', name: 'Travel laptop', platform: 'windows', used: null, ...says('off') },
]
export const tablet: Device = { id: 'tablet', name: 'Kitchen tablet', platform: 'android', used: null, ...unknown }
const signedIn: Account = { state: 'in', email: 'ann@example.com', problem: null }

export const usual: Remote = {
  name: 'Desk PC', access: true, online: true, account: signedIn, devices: [office, phone, living, laptop], asking: false, connected: [],
  browsers: false, visitors: [], microphone: null, keepAwake: true, startWithWindows: true, lidSleeps: false,
}
/** Nobody is signed in on this PC. */
export const out = (problem: Problem | null = null): Partial<Remote> =>
  ({ account: { state: 'out', email: null, problem }, devices: [], asking: false, connected: [], microphone: null })

const models: Record<Maker, { id: string; name: string }[]> = {
  anthropic: [
    { id: 'claude-opus-5-6', name: 'Claude Opus 5.6' },
    { id: 'claude-sonnet-5-6', name: 'Claude Sonnet 5.6' },
    { id: 'claude-haiku-5-5', name: 'Claude Haiku 5.5' },
  ],
  openai: [
    { id: 'gpt-6.2-sol', name: 'GPT-6.2 Sol' },
    { id: 'gpt-6.1-terra', name: 'GPT-6.1 Terra' },
    { id: 'gpt-6-luna', name: 'GPT-6 Luna' },
  ],
  google: [
    { id: 'gemini-4-carbon', name: 'Gemini 4 Carbon' },
    { id: 'gemini-4-neon', name: 'Gemini 4 Neon' },
    { id: 'gemini-helium', name: 'Gemini Helium' },
  ],
}
const makers = Object.keys(models) as Maker[]
const maker = (model: string) => makers.find(id => models[id].some(({ id }) => id === model))

const problems: Problem[] = ['noInternet', 'cancelled', 'ended', 'removed', 'unavailable', 'full', 'leaving', 'failed']

/** What this PC can look like: ?pc=… */
const states: Record<string, Partial<Remote>> = {
  out: out(),
  ...Object.fromEntries(problems.map(problem => [problem, out(problem)])),
  alone: { devices: [] },
  one: { devices: [phone] },
  two: { devices: [office, phone] },
  many: { devices: [...usual.devices, tablet, ...['Workshop', 'Studio', 'Server in the basement'].map((name): Device => ({ ...living, id: name, name }))] },
  online: { devices: [...usual.devices, ...['Workshop', 'Studio with a rather long name'].map((name): Device => ({ ...office, id: name, name }))] },
  away: { devices: [living, laptop] },
  long: {
    name: 'WORKSTATION-IN-THE-BASEMENT-NEXT-TO-THE-PRINTER',
    account: { ...signedIn, email: 'ann.catherine.montgomery-featherstone@mail.a-rather-long-company-name.example.com' },
    devices: [
      { ...phone, id: 'long', name: 'The very old phone from the drawer in the kitchen that somebody should really clean up some day' },
      { ...office, name: 'DESKTOP-NEXT-TO-THE-WINDOW-ON-THE-SECOND-FLOOR-BEHIND-THE-PLANT-FROM-GRANDMA' }, laptop,
    ],
  },
  asking: { asking: true, devices: usual.devices.map(device => ({ ...device, ...unknown })) },
  remembered: { asking: true, devices: usual.devices.map(device => ({ ...device, here: null })) },
  offline: { online: false },
  off: { access: false },
  connected: { connected: ['phone'] },
  visited: { connected: ['office'] },
  speaking: { connected: ['phone'], microphone: 'phone' },
  both: { connected: ['phone', 'office'] },
  crowd: { connected: ['phone', 'office', 'laptop'], microphone: 'phone' },
  lid: { lidSleeps: true },
}

/** What happens after three seconds: ?then=… */
const later: Record<string, (remote: Remote) => Partial<Remote>> = {
  added: ({ devices }) => ({ devices: [...devices, tablet] }),
  'added-pc': ({ devices }) => ({ devices: [...devices, { ...office, id: 'studio', name: 'Studio' }] }),
  offline: ({ devices }) => ({ devices: devices.map(device => (device.here ? { ...device, ...says('no') } : device)) }),
  gone: ({ devices }) => ({ devices: devices.slice(1) }),
  connected: () => ({ connected: ['phone'] }),
  second: ({ connected }) => ({ connected: [...connected, 'office'] }),
  removed: () => out('removed'),
}

const nothing: Post = { jobs: [], past: [], older: [] }
const who = ({ id, name, platform }: Device) => ({ id, name, ...(platform !== 'windows' && { phone: true }) })
/** 3 of 12 files to the office. */
export const job = (more: Partial<PostJob> = {}): PostJob => ({
  id: 'job', out: true, with: who(office), state: 'moving', why: null, name: null, files: 12, nth: 3, bytes: 700e6, size: 2e9, left: 130, direct: true, ...more,
})
const still = { nth: 0, bytes: 0, left: null, direct: null }
/** 12 files that arrived in the office just now. */
export const past = (more: Partial<PostPast> = {}): PostPast => ({
  id: 'past', out: true, with: who(office), at: daysAgo(0), state: 'done', why: null, name: null, files: 12, size: 2e9, failed: 0, first: null, same: 0, left: 0,
  again: false, open: false, ...more,
})
const waits = (why: PostJob['why']): Partial<Post> => ({ jobs: [job({ state: 'waiting', why, left: null, direct: null })] })

/** The list of what was sent and received some time ago. */
const list: PostPast[] = [
  past({ id: 'plan', out: false, with: who(laptop), at: daysAgo(1), name: 'Garden plan.pdf', files: 1, size: 2.1e6, open: true }),
  past({ id: 'invoice', at: daysAgo(1), name: 'Invoice December.pdf', files: 1, size: 184e3 }),
  past({ id: 'film', with: who(living), at: daysAgo(2), state: 'failed', why: 'full', name: 'Birthday film.mp4', files: 1, size: 8.4e9, failed: 1, again: true }),
]

const backup = { name: 'Backup of the studio', files: 4210, nth: 1300, size: 400e9 }

/** Files on their way, and what the list already has: ?files=… */
const posts: Record<string, Partial<Post>> = {
  sending: { jobs: [job()], past: list },
  receiving: { jobs: [job({ out: false })] },
  one: { jobs: [job({ name: 'Garden film.mp4', files: 1, nth: 1, left: 40 })] },
  // So it is for the first three seconds.
  starting: { jobs: [job({ nth: 1, bytes: 0, left: null })] },
  next: { jobs: [job(), job({ ...still, id: 'next', state: 'waiting', files: 2, size: 9e6 })] },
  slow: { jobs: [job({ direct: false, left: 4000 })] },
  looking: { jobs: [job({ ...still, state: 'looking', name: 'Holiday pictures' })] },
  checking: { jobs: [job({ ...still, state: 'checking' })] },
  waiting: waits('away'),
  'waiting-noInternet': waits('noInternet'),
  'waiting-off': waits('off'),
  'waiting-older': { ...waits('older'), older: [office.id] },
  // Very much at once.
  far: { jobs: [job({ ...still, ...backup, state: 'waiting', why: 'far' })] },
  paused: { jobs: [job({ ...backup, state: 'waiting', why: 'paused', left: null, direct: null })], past: list },
  reading: { jobs: [job({ ...backup, state: 'reading', bytes: 250e9, left: 1500 })] },
  'reading-here': { jobs: [job({ ...backup, out: false, state: 'reading', bytes: 250e9, left: 1500 })] },
  huge: { jobs: [job({ ...backup, bytes: 120e9, left: 4300 })], past: [past({ ...backup, id: 'whole', same: 4210, at: daysAgo(1) }), ...list] },
  // More than the page has lines for.
  several: {
    jobs: [
      job(), job({ id: 'in', out: false, with: who(phone), name: 'Lake in the morning.mp4', files: 1, nth: 1 }),
      ...[living, laptop, { ...living, id: 'studio', name: 'Studio' }].map(pc => job({ ...still, id: pc.id, with: who(pc), state: 'waiting', why: pc === laptop ? 'off' : 'away' })),
    ],
  },
  older: { older: [office.id] },
  list: { past: list },
  many: {
    past: [
      ...list, past({ id: 'some', failed: 2, first: { name: 'Letter.docx', why: 'inUse' }, at: daysAgo(3), again: true }),
      past({ id: 'links', name: 'Holiday pictures', left: 3, at: daysAgo(4) }), past({ id: 'here', state: 'cancelled', at: daysAgo(5) }),
      past({ id: 'there', state: 'cancelled', why: 'cancelled', at: daysAgo(6) }),
      past({ id: 'long', out: false, name: 'The minutes of the meeting about the new offices in spring, with all the changes from last week.docx', files: 1, size: 88e3, at: daysAgo(400), open: true }),
    ],
  },
}

/** Everything that can be a reason for a file. */
const whys: PostWhy[] = ['full', 'gone', 'changed', 'inUse', 'denied', 'long', 'many', 'folders', 'failed']
const lake = { name: 'Lake in the morning.mp4', files: 1, size: 44e6 }
const lost = (why: PostPast['why'], more: Partial<PostPast> = {}) => past({ ...lake, state: 'failed', why, failed: 1, again: true, ...more })

/** Files that come to this end after a moment, because the page only tells what it saw: ?files=… */
const ends: Record<string, PostPast> = {
  sent: past(),
  received: past({ out: false, files: 3, size: 14e6, open: true }),
  'received-one': past({ out: false, ...lake, open: true }),
  some: past({ failed: 2, first: { name: 'Letter.docx', why: 'inUse' }, again: true }),
  'received-some': past({ out: false, failed: 2, first: { name: 'Letter.docx', why: 'changed' }, open: true }),
  links: past({ name: 'Holiday pictures', left: 3 }),
  checked: past({ same: 12 }),
  cancelled: past({ state: 'cancelled' }),
  'cancelled-there': past({ state: 'cancelled', why: 'cancelled' }),
  ...Object.fromEntries([...whys, 'removed' as const, 'late' as const].map(why => ['failed-' + why, lost(why)])),
  'received-full': lost('full', { out: false, again: false }),
}

const thing = (name: string, size = 0): Item => ({ name, folder: !size, size, time: 1.79e12 })
/** What is in the folders of every pretended PC, by their paths. */
export const shown: Record<string, Item[]> = {
  '': ['desktop', 'documents', 'downloads', 'pictures', 'music', 'videos', 'C:', 'D:'].map(name => thing(name)),
  documents: [
    thing('Letters'), thing('Taxes 2026'), thing('The minutes of all the meetings about the new offices in spring'), thing('Budget.xlsx', 48e3),
    thing('Garden plan.pdf', 2.1e6), thing('Invoice December.pdf', 184e3),
    thing('The minutes of the meeting about the new offices in spring, with all the changes from last week.docx', 88e3),
  ],
  'documents/Letters': [thing('Ada.docx', 21e3), thing('Bank.docx', 19e3)],
  pictures: [thing('Holiday pictures'), ...Array.from({ length: 60 }, (_, n) => thing(`Picture ${n + 1}.jpg`, 3e6 + n * 1e4))],
}

export type Args = Want & {
  path: string[]; names: string[]
  tab: number; to: string; device: string | null; folder: boolean; patch: Partial<Choices>
  id: string; name: string; pc: string | null; on: boolean; both: boolean; keepAwake: boolean; startWithWindows: boolean
  key: string; model: string; maker: Maker; paths: string[]; offer: number; job: Job; message: ToHost; events: Channel<RemoteEvent>; media: Channel<ArrayBuffer>
}
export type Other = { take(message: ToHost): void; shown(id: number): void; stop(): void; files?(job: Job, cancel: boolean): void; board?(): Board | null }

/** The person in the browser, who needs a moment. */
let browser: ReturnType<typeof setTimeout> | undefined
/** Files on their way. */
let moving: ReturnType<typeof setInterval> | undefined

/** `connect` plays the other PC. `signingIn` is how the person in the browser decides. */
export function pretend(remote = usual, connect?: (args: Args) => Other, signingIn: Problem | null = null, refuse = false) {
  clearTimeout(browser)
  clearInterval(moving)
  /** The PCs that are open, by the numbers of their tabs. */
  const others = new Map<unknown, Other | undefined>()
  let voice = { phase: 'idle', message: '' }
  let lastPc: string | null = null
  let admin = false
  let guard = false
  let cable = 'possible'
  let hinted = false
  let helper: Helper = { on: false, model: models.anthropic[0].id, makers: makers.map(id => ({ id, key: false, models: models[id] })) }
  const keep = (id: Maker | undefined, key: boolean) => helper.makers.map(maker => (maker.id === id ? { ...maker, key } : maker))
  const calls: [string, Record<string, unknown>][] = []
  const change = (patch: Partial<Remote>) => {
    remote = { ...remote, ...patch }
    return emit('remote-changed', remote)
  }
  let update: Update = { state: 'none', version: '' }
  const offer = (next: Update) => {
    update = next
    return emit('update-changed', update)
  }
  let visits: Visit[] = [
    { id: 'phone', name: 'My phone', from: daysAgo(0) - 1500, until: null, here: true },
    { id: 'office', name: 'Office PC', from: daysAgo(1), until: daysAgo(1) + 5400, here: false },
    { id: 'phone', name: 'My phone', from: daysAgo(3), until: null, here: false },
  ]
  const visit = (next: Visit[]) => emit('visits-changed', visits = next)
  let choices: Choices = {
    folder: null, tell: true, lidRead: false, hearRead: false, quality: 'auto', sound: true, keys: true, touchpad: false, clipboard: true, menu: true, windows: false, jumps: {}, pcs: {},
    together: true, mine: [{ name: 'Dictate', keys: [17, 18, 124] }, { name: 'Focus', keys: [126] }],
  }
  const choose = (patch: Partial<Choices>) => {
    choices = { ...choices, ...patch, pcs: { ...choices.pcs, ...patch.pcs } }
    return emit('choices-changed', choices)
  }
  let post = nothing
  const deliver = (patch: Partial<Post>) => {
    post = { ...post, ...patch }
    return emit('files-changed', post)
  }
  /** Moves all files a little. One batch needs about ten seconds, and each device gets one after the other. */
  function carry() {
    const busy = new Set<string>()
    const over: PostPast[] = []
    const jobs = post.jobs.flatMap((now): PostJob[] => {
      if (now.why) return [now]
      if (busy.has(now.with.id)) return [{ ...now, state: 'waiting' }]
      busy.add(now.with.id)
      if (now.state !== 'moving') return [{ ...now, state: now.state === 'waiting' ? 'looking' : 'moving', direct: true }]
      const bytes = Math.min(now.size, now.bytes + now.size / 50)
      if (bytes < now.size) return [{ ...now, bytes, nth: Math.ceil((bytes / now.size) * now.files), left: Math.ceil((1 - bytes / now.size) * 10) }]
      const { id, out, with: pc, name, files, size } = now
      over.push(past({ id, out, with: pc, name, files, size, open: !out }))
      return []
    })
    if (!busy.size) clearInterval(moving)
    else void deliver({ jobs, past: [...over, ...post.past] })
  }
  function begin(more: Partial<PostJob>) {
    clearInterval(moving)
    moving = setInterval(carry, 200)
    return deliver({ jobs: [...post.jobs, job({ ...still, id: crypto.randomUUID(), state: 'waiting', ...more })] })
  }
  function give(to: string, more: Partial<PostJob>) {
    const pc = remote.devices.find(device => device.id === to)
    if (!pc) throw 'This device is not in your list any more.'
    return begin({ with: who(pc), ...more })
  }
  const answers: Record<string, (args: Args) => unknown> = {
    choices_status: () => choices,
    choices_change: ({ patch: { jumps = {}, ...patch } }) => choose({
      ...patch, jumps: Object.fromEntries(Object.entries({ ...choices.jumps, ...jumps }).filter(([, keys]) => keys !== null)),
    }),
    choices_folder: () => choose({ folder: 'Pictures' }),
    choices_together: ({ on }) => choose({ together: on }),
    files_status: () => post,
    files_pick: ({ to, folder }) => give(to, folder ? { name: 'Holiday pictures', files: 48 } : { files: 3, size: 14e6 }),
    files_send: ({ to, paths }) => give(to, { name: paths.length === 1 ? paths[0].replace(/^.*[\\/]/, '') : null, files: paths.length, size: paths.length * 5e6 }),
    folders_list: ({ path }): Folder => ({ items: shown[path.join('/')] ?? [], more: false }),
    folders_send: ({ to, names }) => give(to, { name: names.length === 1 ? names[0] : null, files: names.length, size: names.length * 5e6 }),
    folders_get: ({ device, names }) => give(device ?? '', { out: false, name: names.length === 1 ? names[0] : null, files: names.length, size: names.length * 5e6 }),
    folders_marked: ({ device }) => give(device ?? '', { out: false, name: 'Letter.txt', files: 1, size: 5e6 }),
    files_cancel({ id }) {
      const gone = post.jobs.find(one => one.id === id)
      if (!gone) return
      const { out, with: pc, name, files, size } = gone
      return deliver({ jobs: post.jobs.filter(one => one !== gone), past: [past({ id, out, with: pc, name, files, size, state: 'cancelled' }), ...post.past] })
    },
    files_again({ id }) {
      const old = post.past.find(one => one.id === id)
      if (!old) return
      post = { ...post, past: post.past.filter(one => one !== old) }
      return begin({ with: old.with, name: old.name, files: old.failed || old.files, size: old.size })
    },
    files_pause({ id, on }) {
      clearInterval(moving)
      moving = setInterval(carry, 200)
      return deliver({ jobs: post.jobs.map(one => (one.id === id ? { ...one, state: 'waiting', why: on ? 'paused' : null, left: null } : one)) })
    },
    files_anyway({ id }) {
      clearInterval(moving)
      moving = setInterval(carry, 200)
      return deliver({ jobs: post.jobs.map(one => (one.id === id ? { ...one, why: null } : one)) })
    },
    files_clear: () => deliver({ past: [] }),
    files_quit: () => {},
    visits_status: () => visits,
    visits_clear: () => visit(visits.filter(({ here }) => here)),
    update_status: () => update,
    update_look: () => update,
    update_install: () => offer({ ...update, state: 'installing' }),
    remote_status: () => remote,
    remote_access: ({ on }) => change({ access: on, connected: [], microphone: null }),
    remote_browsers: ({ on }) => change({ browsers: on }),
    remote_end({ device }) {
      const connected = device ? remote.connected.filter(id => id !== device) : []
      return change({ connected, microphone: connected.find(id => id === remote.microphone) ?? null })
    },
    remote_settings: ({ keepAwake, startWithWindows }) => change({ keepAwake, startWithWindows }),
    remote_lid: () => change({ lidSleeps: false }),
    account_sign_in() {
      clearTimeout(browser)
      browser = setTimeout(change, 4000, signingIn ? out(signingIn) : { account: signedIn, devices: usual.devices })
      return change({ account: { state: 'opening', email: null, problem: null } })
    },
    account_cancel() {
      clearTimeout(browser)
      return change(out())
    },
    account_sign_out: () => change(out()),
    device_rename: ({ id, name }) => change({ devices: remote.devices.map(device => (device.id === id ? { ...device, name: name || 'DESKTOP-4K7QX' } : device)) }),
    device_remove: ({ id }) => change({ devices: remote.devices.filter(device => device.id !== id) }),
    device_cancel: () => {},
    computer_connect: args => void others.set(args.tab, connect?.(args)),
    computer_front: () => {},
    computers_apart: () => [],
    computers_back: () => [],
    computer_window: () => {},
    window_home: () => {},
    window_step: () => {},
    window_go: () => {},
    computer_send: ({ tab, message }) => others.get(tab)?.take(message),
    computer_shown: ({ tab, id }) => others.get(tab)?.shown(id as unknown as number),
    computer_disconnect: ({ tab }) => others.get(tab)?.stop(),
    computer_pick: ({ tab }) => others.get(tab)?.files?.('send', false),
    computer_give: ({ tab }) => others.get(tab)?.files?.('send', false),
    computer_save: ({ tab }) => others.get(tab)?.files?.('save', false),
    computer_stop: ({ tab, job }) => others.get(tab)?.files?.(job, true),
    computer_speak: () => {},
    computer_words: () => true,
    computer_board: ({ tab }) => others.get(tab)?.board?.() ?? null,
    computer_picture: () => 'Office 2026-12-29 03.10.00.png',
    files_open: () => {},
    report_save: () => 'NodeDesk report 2026-12-31 20.10.00.txt',
    files_hint: () => !hinted && (hinted = true),
    helper_status: () => helper,
    async helper_start({ key, model }) {
      await new Promise(done => setTimeout(done, 300))
      if (key === 'wrong') throw 'The AI service does not accept this key. Check that you have copied all of it.'
      helper = { on: true, model, makers: keep(maker(model), true) }
    },
    helper_settings: ({ on, model }) => void (helper = { ...helper, on, model }),
    helper_forget: args => void (helper = { ...helper, on: helper.on && maker(helper.model) !== args.maker, makers: keep(args.maker, false) }),
    admin_status: () => admin,
    admin_first: () => null,
    admin_all({ both }) {
      admin ||= both
      guard = true
    },
    admin_change({ on }) {
      if (refuse) throw 'Windows did not get your approval, so nothing has changed.'
      admin = on
    },
    guard_status: () => guard,
    guard_change({ on }) {
      if (refuse) throw 'Windows did not get your approval, so nothing has changed.'
      guard = on
    },
    cable_status: () => cable,
    async cable_set_up() {
      await new Promise(done => setTimeout(done, 300))
      if (refuse) throw 'Windows did not get your approval, so nothing has changed.'
      cable = 'there'
    },
    rdp_remembered: () => lastPc,
    rdp_remember: ({ pc }) => void (lastPc = pc),
    voice_status: () => voice,
    voice_start: () => void (voice = { phase: 'listening', message: 'Ready.' }),
    voice_stop: () => void (voice = { phase: 'idle', message: '' }),
    'plugin:window|is_visible': () => true,
    'plugin:window|is_minimized': () => false,
    'plugin:window|set_title': () => null,
    'plugin:app|version': () => '2.0.0',
  }
  mockWindows('main')
  mockIPC((command, args) => {
    calls.push([command, args as Record<string, unknown>])
    return answers[command]?.(args as Args)
  }, { shouldMockEvents: true })
  return { calls, change, offer, deliver, begin, choose, visit, answers }
}

/**
 * Starts what the address of the page asks for. ?answer=failed is how signing
 * in ends, ?fails=device_rename lets a command fail after a moment,
 * ?update=ready offers a newer version, and ?other=… is what desktop.ts shows.
 * ?files=sending stands still, ?files=moving really moves, ?then=quit asks before
 * quitting. ?folder=Pictures is another folder for received files. ?held=Office PC holds files over what has this name, ?held=beside
 * somewhere else, and with &then=dropped they are let go. ?press=Settings
 * presses what has this name, and several of them one after the other.
 * ?own=Office PC is the window of this PC alone, and ?menu=Office PC opens the
 * menu of its tab. Everything can stand together: ?pc=connected&files=sending.
 */
export async function start(address: string) {
  // What a page before this one left behind.
  sessionStorage.clear()
  const asked = new URLSearchParams(address)
  const word = (name: string) => asked.get(name) ?? ''
  const { desktop } = await import('./desktop')
  const remote = { ...usual, ...states[word('pc')] }
  const pc = pretend(remote, args => desktop(word('other'), args), problems.find(problem => problem === word('answer')))
  // The window that belongs to one PC. main.tsx starts this before the page is drawn.
  const own = remote.devices.find(({ name }) => name === word('own'))
  if (own) {
    mockWindows('pc-7')
    pc.answers.window_about = () => ({ tab: 7, id: own.id, name: own.name, handed: false })
  }
  if (word('pc') === 'opening') void pc.answers.account_sign_in({} as Args)
  if (word('pc') === 'starting') pc.answers.remote_status = () => new Promise(() => {})
  if (word('fails')) pc.answers[word('fails')] = async () => {
    await new Promise(done => setTimeout(done, 1500))
    throw 'That did not work. Try again in a moment.'
  }
  const state = (['ready', 'installing', 'failed'] as const).find(state => state === word('update'))
  if (state) void pc.offer({ state, version: '2.1.0' })
  if (word('folder')) void pc.choose({ folder: word('folder') })
  const files = word('files')
  if (files === 'moving') void pc.begin({ size: 2e9, nth: 0 })
  else if (posts[files]) void pc.deliver(posts[files])
  const end = ends[files]
  if (end) {
    const { id, out, with: from, name, files: count, size } = end
    void pc.deliver({ jobs: [job({ id, out, with: from, name, files: count, nth: count, size, bytes: size * 0.95, left: 1 })], past: list })
    setTimeout(() => void pc.deliver({ jobs: [], past: [end, ...list] }), 1500)
  }
  // look/look.mjs waits for this. Some things come only after a while.
  const moment = word('then') ? 3500 : end || word('other') ? 2500 : 0
  void Promise.all([use(asked.getAll('press'), word('held'), word('then') === 'dropped', word('menu')), new Promise(done => setTimeout(done, moment))])
    .then(() => Object.assign(window, { used: true }))
  if (word('then') === 'quit') setTimeout(() => void emit('files-quit'), 3000)
  const happens = later[word('then')]
  if (happens) setTimeout(() => void pc.change(happens(remote)), 3000)
}

const named = (element: Element) => (element.getAttribute('aria-label') ?? element.textContent ?? '').trim()

/** What has this name, as soon as it is there. */
async function find(kind: string, name: string): Promise<Element | undefined> {
  for (let tries = 0; tries < 100; tries++) {
    const found = [...document.querySelectorAll(kind)].find(element => named(element) === name && !element.closest('[inert]'))
    if (found) return found
    await new Promise(done => setTimeout(done, 100))
  }
  console.warn(`Nothing is called ${name}`)
}

/** The mouse of somebody who looks at the page. A program without a window has none. */
async function use(names: string[], over: string, drop: boolean, menu: string) {
  for (const name of names) {
    const found = await find('button, a, summary, input, [role^=menuitem], [role=radio]', name)
    if (found instanceof HTMLElement) found.click()
    // The page changes a moment later.
    await new Promise(done => setTimeout(done, 50))
  }
  if (menu) {
    const on = await find('[role=tab]', menu)
    const place = on?.getBoundingClientRect()
    on?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: (place?.x ?? 0) + 20, clientY: (place?.y ?? 0) + 20 }))
  }
  if (!over) return
  const place = over === 'beside' ? undefined : (await find('p, h2, h3, span', over))?.getBoundingClientRect()
  // The page begins to listen a moment after it is there, and that of another PC only when it is connected.
  await new Promise(done => setTimeout(done, 1500))
  // Windows counts real points of the screen.
  const position = { x: ((place?.x ?? 0) + 2) * devicePixelRatio, y: ((place?.y ?? 0) + 2) * devicePixelRatio }
  const paths = ['C:\\Pictures\\Lake.jpg', 'C:\\Pictures\\Boat.jpg', 'C:\\Pictures\\House.jpg']
  await emit('tauri://drag-enter', { paths, position })
  await emit('tauri://drag-over', { position })
  if (drop) setTimeout(() => void emit('tauri://drag-drop', { paths, position }), 3000)
}
