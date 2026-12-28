// A pretended native half, for tests and for looking at the window in a
// browser: "npm run dev", then for example http://localhost:1420/?pc=failed or
// http://localhost:1420/?then=added. Everything that can be asked for is in
// `states`, `later` and `start`. No build contains this folder.

import type { Channel } from '@tauri-apps/api/core'
import { emit } from '@tauri-apps/api/event'
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import type { Account, Device, Helper, Here, Job, Maker, Problem, Remote, RemoteEvent, ToHost, Update, Want } from '../lib/remote'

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
  name: 'Desk PC', access: true, online: true, account: signedIn, devices: [office, phone, living, laptop], asking: false, connected: null,
  microphone: false, keepAwake: true, startWithWindows: true, lidSleeps: false,
}
/** Nobody is signed in on this PC. */
export const out = (problem: Problem | null = null): Partial<Remote> =>
  ({ account: { state: 'out', email: null, problem }, devices: [], asking: false, connected: null, microphone: false })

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

const problems: Problem[] = ['noInternet', 'cancelled', 'ended', 'removed', 'unavailable', 'full', 'failed']

/** What this PC can look like: ?pc=… */
const states: Record<string, Partial<Remote>> = {
  out: out(),
  ...Object.fromEntries(problems.map(problem => [problem, out(problem)])),
  alone: { devices: [] },
  one: { devices: [phone] },
  many: { devices: [...usual.devices, tablet, ...['Workshop', 'Studio', 'Server in the basement'].map((name): Device => ({ ...living, id: name, name }))] },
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
  connected: { connected: 'phone' },
  speaking: { connected: 'phone', microphone: true },
  lid: { lidSleeps: true },
}

/** What happens after three seconds: ?then=… */
const later: Record<string, (remote: Remote) => Partial<Remote>> = {
  added: ({ devices }) => ({ devices: [...devices, tablet] }),
  offline: ({ devices }) => ({ devices: devices.map(device => (device.here ? { ...device, ...says('no') } : device)) }),
  gone: ({ devices }) => ({ devices: devices.slice(1) }),
  connected: () => ({ connected: 'phone' }),
  removed: () => out('removed'),
}

export type Args = Want & {
  id: string; name: string; pc: string | null; on: boolean; keepAwake: boolean; startWithWindows: boolean
  key: string; model: string; maker: Maker; paths: string[]; offer: number; job: Job; message: ToHost; events: Channel<RemoteEvent>; media: Channel<ArrayBuffer>
}
export type Other = { take(message: ToHost): void; shown(id: number): void; stop(): void; files?(job: Job, cancel: boolean): void }

/** The person in the browser, who needs a moment. */
let browser: ReturnType<typeof setTimeout> | undefined

/** `connect` plays the other PC. `signingIn` is how the person in the browser decides. */
export function pretend(remote = usual, connect?: (args: Args) => Other, signingIn: Problem | null = null, refuse = false) {
  clearTimeout(browser)
  let other: Other | undefined
  let voice = { phase: 'idle', message: '' }
  let lastPc: string | null = null
  let admin = false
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
  const answers: Record<string, (args: Args) => unknown> = {
    update_status: () => update,
    update_install: () => offer({ ...update, state: 'installing' }),
    remote_status: () => remote,
    remote_access: ({ on }) => change({ access: on, connected: null, microphone: false }),
    remote_end: () => change({ connected: null, microphone: false }),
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
    computer_connect: args => void (other = connect?.(args)),
    computer_send: ({ message }) => other?.take(message),
    computer_shown: ({ id }) => other?.shown(id as unknown as number),
    computer_disconnect: () => other?.stop(),
    computer_pick: () => other?.files?.('send', false),
    computer_give: () => other?.files?.('send', false),
    computer_save: () => other?.files?.('save', false),
    computer_stop: ({ job }) => other?.files?.(job, true),
    helper_status: () => helper,
    async helper_start({ key, model }) {
      await new Promise(done => setTimeout(done, 300))
      if (key === 'wrong') throw 'The AI service does not accept this key. Check that you have copied all of it.'
      helper = { on: true, model, makers: keep(maker(model), true) }
    },
    helper_settings: ({ on, model }) => void (helper = { ...helper, on, model }),
    helper_forget: args => void (helper = { ...helper, on: helper.on && maker(helper.model) !== args.maker, makers: keep(args.maker, false) }),
    admin_status: () => admin,
    admin_change({ on }) {
      if (refuse) throw 'Windows did not get your approval, so nothing has changed.'
      admin = on
    },
    rdp_remembered: () => lastPc,
    rdp_remember: ({ pc }) => void (lastPc = pc),
    voice_status: () => voice,
    voice_start: () => void (voice = { phase: 'listening', message: 'Ready.' }),
    voice_stop: () => void (voice = { phase: 'idle', message: '' }),
    'plugin:window|is_visible': () => true,
    'plugin:window|is_minimized': () => false,
    'plugin:app|version': () => '2.0.0',
  }
  mockWindows('main')
  mockIPC((command, args) => {
    calls.push([command, args as Record<string, unknown>])
    return answers[command]?.(args as Args)
  }, { shouldMockEvents: true })
  return { calls, change, offer, answers }
}

/**
 * Starts what the address of the page asks for. ?answer=failed is how signing
 * in ends, ?fails=device_rename lets a command fail after a moment,
 * ?update=ready offers a newer version, and ?other=… is what desktop.ts shows.
 */
export async function start(address: string) {
  const asked = new URLSearchParams(address)
  const word = (name: string) => asked.get(name) ?? ''
  const { desktop } = await import('./desktop')
  const remote = { ...usual, ...states[word('pc')] }
  const pc = pretend(remote, args => desktop(word('other'), args), problems.find(problem => problem === word('answer')))
  if (word('pc') === 'opening') void pc.answers.account_sign_in({} as Args)
  if (word('pc') === 'starting') pc.answers.remote_status = () => new Promise(() => {})
  if (word('fails')) pc.answers[word('fails')] = async () => {
    await new Promise(done => setTimeout(done, 1500))
    throw 'That did not work. Try again in a moment.'
  }
  const state = (['ready', 'installing', 'failed'] as const).find(state => state === word('update'))
  if (state) void pc.offer({ state, version: '2.1.0' })
  const happens = later[word('then')]
  if (happens) setTimeout(() => void pc.change(happens(remote)), 3000)
}
