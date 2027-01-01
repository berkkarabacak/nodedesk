import { getVersion } from '@tauri-apps/api/app'
import { Files, History, Info, Keyboard, Mic, Monitor, MonitorSmartphone, Sparkles, User } from 'lucide-react'
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react'
import { useAttempt } from '../components/attempt'
import { useFocusKept } from '../components/focus'
import { Fold, Group, Row, Way } from '../components/Group'
import { Button, Halves, Page, Question, Switch } from '../components/parts'
import { useChoices } from '../lib/choices'
import { chooseMicrophoneDefault, microphoneDefault, onChoice } from '../lib/devices'
import { CONTROLS, jumps, keysOf, shown, wrong, type Jump } from '../lib/jumps'
import { account, admin, cable, choices, files, helper, PRIVACY, thisPc, update, type Choices, type Remote } from '../lib/remote'
import { CABLE, CABLE_FROM, CABLE_POSSIBLE, DOWNLOADS, LID, LOOKS, MENU, MICROPHONE_DEFAULT, NEWEST, PICTURES, pictureSaved, reachable, received, REPORT, SAVE_IN, SHARE, TELL, TOGETHER, UPDATES, vkName, WINDOWS } from '../lib/words'
import { LID_DONE } from './home/Notice'
import { useUpdate } from './home/Update'

const SOURCE = 'https://github.com/berkkarabacak/nodedesk'
const link = 'text-accent underline-offset-2 hover:underline'
const HERE = 'This PC'
const ABOUT = 'About NodeDesk'
/** The button that opens and closes this group. */
const headOf = (group: string) => `section[aria-label="${group}"] [aria-expanded]`

type Props = { remote: Remote | null; onBack: () => void; onOpen: (page: 'helper' | 'voice' | 'desktop' | 'visits' | 'licences') => void }

export default function Settings({ remote, onBack, onOpen }: Props) {
  const kept = useChoices()
  const [helping, setHelping] = useState(false)
  useEffect(() => void helper.status().then(({ on }) => setHelping(on), () => {}), [])

  return (
    <Page title="Settings" onBack={onBack}>
      <div className="space-y-2">
        {remote?.account.state === 'in' && <Account email={remote.account.email} together={kept?.together ?? null} />}
        {remote && <ThisPc remote={remote} kept={kept} />}
        {kept && <Received kept={kept} />}
        {kept && <OtherPc kept={kept} />}
        {kept && <Shortcuts kept={kept} remote={remote} />}
        <Group>
          <Way
            icon={Sparkles} title="AI helper" onClick={() => onOpen('helper')}
            text={`${helping ? 'On.' : 'Off.'} Say what you want done on this PC, and an AI does it while you watch.`}
          />
          <Way icon={Mic} title="Voice control" text="Use this PC with spoken English commands." onClick={() => onOpen('voice')} />
          <Way icon={Monitor} title="Windows Remote Desktop" text="Open a connection with the program that is part of Windows." onClick={() => onOpen('desktop')} />
          <Way icon={History} title="Past connections" text="Which of your devices used this PC, and when." onClick={() => onOpen('visits')} />
        </Group>
        <About onLicences={() => onOpen('licences')} folder={kept?.folder ?? undefined} />
      </div>
    </Page>
  )
}

function Account({ email, together }: { email: string | null; together: boolean | null }) {
  const [asked, setAsked] = useState(false)
  return (
    <section aria-label="Account">
      <Group>
        <Row icon={User} title={email ?? 'Your Google account'} text="Signed in with Google." end={<Button onClick={() => setAsked(true)}>Sign out</Button>} />
        {together !== null && <Setting label={TOGETHER[0]} hint={TOGETHER[1]} on={together} change={choices.together} />}
      </Group>
      {asked && (
        <Question
          title="Sign out on this PC?"
          text="This PC cannot be controlled and cannot control your other devices until somebody signs in here again. The other devices stay signed in."
          no="Stay signed in" yes="Sign out" doing="Signing out…" action={account.signOut} onClose={() => setAsked(false)}
        />
      )}
    </section>
  )
}

function ThisPc({ remote, kept: chosen }: { remote: Remote; kept?: Choices | null }) {
  const { access, keepAwake, startWithWindows, lidSleeps } = remote
  const [reaching, setReaching] = useState(false)
  const [asked, setAsked] = useState(false)
  const lid = useAttempt()
  const [pressed, setPressed] = useState(false)
  const kept = useFocusKept(headOf(HERE))
  /** What is shown is what really holds, also after something went wrong. */
  const reach = (on: boolean) => admin.change(on).finally(async () => setReaching(await admin.status()))
  useEffect(() => void admin.status().then(setReaching, () => {}), [])

  return (
    <div {...kept}>
      <Fold start icon={Monitor} title={HERE} text={reachable({ ...remote, connected: [] })[2] ?? ''}>
        <Setting
          label="Allow connections to this PC" hint="When this is off, no device can connect. Your devices stay in the list."
          on={access} change={thisPc.access}
        />
        <Setting
          label="Start with Windows" hint="NodeDesk then waits next to the clock for your devices."
          on={startWithWindows} change={on => thisPc.settings(keepAwake, on)}
        />
        <Setting
          label="Stay awake while plugged in" on={keepAwake} change={on => thisPc.settings(on, startWithWindows)}
          // Whoever turned it off has to know what is missing now.
          hint={`Your devices cannot use a PC that is asleep or locked.${keepAwake ? '' : ' Many laptops lock themselves when the screen goes off. When this is on, NodeDesk keeps the screen on with the lid closed, so the PC stays unlocked.'}`}
        />
        {(lidSleeps || pressed) && (
          <Row
            inside title={LID[0]} text={<Says problem={lid.problem}>{lidSleeps ? LID[1] : LID_DONE}</Says>}
            end={lidSleeps && <Button busy={lid.busy} onClick={() => { setPressed(true); void lid.attempt(thisPc.lid) }}>Keep it on while plugged in</Button>}
          />
        )}
        {chosen && <Setting label={SHARE[0]} hint={SHARE[1]} on={chosen.clipboard} change={clipboard => choices.change({ clipboard })} />}
        <Setting
          label="Control programs that run as administrator" hint="For windows such as the Task Manager. Windows asks for your approval here."
          on={reaching} change={async on => (on ? setAsked(true) : reach(false))}
        />
        <Microphone />
      </Fold>
      {asked && (
        <Question
          title="Control programs that run as administrator?"
          text="A small part of NodeDesk then runs as administrator while a device is connected. Other programs in your Windows account could misuse it to get the same rights, so turn this on only if you need it. It counts from the next connection on. The lock screen, permission questions and the AI helper stay without it."
          no="Cancel" yes="Turn on" doing="Waiting for Windows…" action={() => reach(true)} onClose={() => setAsked(false)}
        />
      )}
    </div>
  )
}

/** What programs here hear the voices of other devices with. */
function Microphone() {
  const { problem, busy, attempt } = useAttempt()
  const [state, setState] = useState('none')
  const look = () => cable.status().then(setState, () => {})
  useEffect(() => void look(), [])
  if (state === 'none') return null
  return (
    <Row
      inside title={CABLE[0]}
      text={<>
        <Says problem={problem}>{state === 'there' ? CABLE[1] : CABLE_POSSIBLE}</Says>{' '}
        {CABLE_FROM[0]} <a href={`https://${CABLE_FROM[1]}`} target="_blank" rel="noreferrer" className={link}>{CABLE_FROM[1]}</a>.
      </>}
      end={state === 'possible' && <Button busy={busy} onClick={() => attempt(cable.setUp).finally(look)}>Set up</Button>}
    />
  )
}

/** Files from other devices. */
function Received({ kept }: { kept: Choices }) {
  const { problem, busy, attempt } = useAttempt()
  const folder = kept.folder ?? DOWNLOADS
  return (
    <Fold start icon={Files} title="Files" text={received(folder)}>
      <Row
        inside title={SAVE_IN} text={<Says problem={problem}>{folder}</Says>}
        end={<Button busy={busy} aria-label="Change the folder for received files" onClick={() => attempt(choices.folder)}>Change</Button>}
      />
      <Setting label={TELL[0]} hint={TELL[1]} on={kept.tell} change={tell => choices.change({ tell })} />
      <Setting label={MENU[0]} hint={MENU[1]} on={kept.menu} change={menu => choices.change({ menu })} />
    </Fold>
  )
}

const fingers = [['touch', 'Touch'], ['touchpad', 'Touchpad']] as const

function OtherPc({ kept: { quality, sound, keys, touchpad, windows } }: { kept: Choices }) {
  const picture = useAttempt()
  const finger = useAttempt()
  const microphone = useSyncExternalStore(onChoice, microphoneDefault)
  const seen = { auto: 'Automatic picture', saver: 'Less data', sharp: 'Sharpest picture' }[quality]
  return (
    <Fold icon={MonitorSmartphone} title="Using another PC" text={`${seen}, sound ${sound ? 'on' : 'off'}, ${touchpad ? 'touchpad' : 'touch'}`}>
      <Row
        inside title="Picture" text={<Says problem={picture.problem}>For all your PCs. Less data helps on a slow connection.</Says>}
        end={<Halves small label="Picture" options={PICTURES} value={quality} onChange={quality => picture.attempt(() => choices.change({ quality }))} />}
      />
      <Setting label={WINDOWS[0]} hint={WINDOWS[1]} on={windows} change={windows => choices.change({ windows })} />
      <Setting
        label="Play the sound of the other PC" hint="You can also turn it off for one PC while you use it."
        on={sound} change={sound => choices.change({ sound })}
      />
      <Switch inside label={MICROPHONE_DEFAULT[0]} hint={MICROPHONE_DEFAULT[1]} on={microphone} onChange={chooseMicrophoneDefault} />
      <Setting
        label="Windows key and Alt+Tab go to the other PC" hint="In full screen. Otherwise they stay on this PC."
        on={keys} change={keys => choices.change({ keys })}
      />
      <Row
        inside title="Fingers on this screen" text={<Says problem={finger.problem}>Touch presses what is under the finger. Touchpad moves the pointer.</Says>}
        end={<Halves small label="Fingers on this screen" options={fingers} value={touchpad ? 'touchpad' : 'touch'} onChange={way => finger.attempt(() => choices.change({ touchpad: way === 'touchpad' }))} />}
      />
    </Fold>
  )
}

/** Every key combination that there is, those for changing between PCs first. */
function Shortcuts({ kept, remote }: { kept: Choices; remote: Remote | null }) {
  const all = jumps(kept, remote?.devices ?? [])
  return (
    <Fold icon={Keyboard} title="Shortcuts" text="Go from one PC to another with a few keys">
      {all.map(jump => <Jumping key={jump.to} jump={jump} all={all} own={jump.to in kept.jumps} />)}
      <Row inside title="Show the controls of the other PC" text="These keys are always the same." end={<Keys>{CONTROLS}</Keys>} />
      {kept.mine.map(({ name, keys }, at) => (
        <Row key={at} inside title={name} text="Made on your phone. You find it under More while you use a PC." end={<Keys>{keys.map(vkName).join('+')}</Keys>} />
      ))}
    </Fold>
  )
}

const Keys = ({ children }: { children: string }) => <kbd className="font-sans text-note text-soft">{shown(children)}</kbd>

/** The keys that lead to one PC. Whoever presses the button presses the new ones next. */
function Jumping({ jump, all, own }: { jump: Jump; all: Jump[]; own: boolean }) {
  const { to, name, keys } = jump
  const [choosing, setChoosing] = useState(false)
  const [bad, setBad] = useState('')
  const { problem, busy, attempt } = useAttempt()
  const button = useRef<HTMLButtonElement>(null)
  const done = () => { setChoosing(false); setBad(''); button.current?.focus() }
  const keep = (next: string | null) => { done(); void attempt(() => choices.change({ jumps: { [to]: next } })) }
  const press = useRef((_: KeyboardEvent) => {})
  press.current = event => {
    if (event.key === 'Tab') return
    event.preventDefault()
    event.stopPropagation()
    if (event.key === 'Escape') return done()
    // Ctrl, Alt and Shift go down before the last one.
    if (event.repeat || ['Control', 'Alt', 'Shift', 'AltGraph', 'Meta'].includes(event.key)) return
    const next = keysOf(event)
    const why = next ? wrong(next, to, all) : 'Hold two of Ctrl, Alt and Shift, and press a letter, a number or an F key.'
    if (why) setBad(why)
    else keep(next)
  }
  useEffect(() => {
    if (!choosing) return
    const hear = (event: KeyboardEvent) => press.current(event)
    window.addEventListener('keydown', hear, true)
    return () => window.removeEventListener('keydown', hear, true)
  }, [choosing])

  const about = choosing ? 'Press the new keys now. If nothing happens, Windows or another program needs them.' : to === 'next' || to === 'previous' ? '' : 'Opens this PC or goes to it.'
  return (
    <div data-choosing={choosing || undefined}>
      <Row
        inside title={name} text={(bad || problem || about) && <Says problem={bad || problem}>{about}</Says>}
        end={
          <div className="flex flex-wrap justify-end gap-2">
            {choosing && own && <Button look="text" onClick={() => keep(null)}>As at first</Button>}
            {choosing && keys && <Button look="text" onClick={() => keep('')}>No keys</Button>}
            <Button ref={button} busy={busy} aria-label={choosing ? undefined : `Keys for ${name}: ${keys ? shown(keys) : 'none'}`} onClick={() => (choosing ? done() : setChoosing(true))}>
              {choosing ? 'Cancel' : keys ? shown(keys) : 'Choose keys'}
            </Button>
          </div>
        }
      />
    </div>
  )
}

function Report({ folder }: { folder?: string }) {
  const { problem, busy, attempt } = useAttempt()
  const [saved, setSaved] = useState('')
  const save = () => {
    setSaved('')
    return attempt(async () => setSaved(pictureSaved(await files.report(new Date()), folder)))
  }
  return (
    <Row
      inside title={REPORT[0]} end={<Button busy={busy} onClick={save}>Save</Button>}
      text={<Says problem={problem}>{saved || REPORT[1]}</Says>}
    />
  )
}

function About({ onLicences, folder }: { onLicences: () => void; folder?: string }) {
  const [version, setVersion] = useState('')
  const newer = useUpdate()
  const { problem, busy, attempt } = useAttempt()
  const [newest, setNewest] = useState(false)
  const kept = useFocusKept(headOf(ABOUT))
  useEffect(() => void getVersion().then(setVersion, () => {}), [])
  // What was found out before is old as soon as there is news.
  const news = newer !== null
  useEffect(() => { if (news) setNewest(false) }, [news])
  const title = `Version ${version}`.trim()
  const look = () => {
    setNewest(false)
    return attempt(async () => setNewest((await update.look()).state === 'none'))
  }
  return (
    <div {...kept}>
      <Fold icon={Info} title={ABOUT} text={newer?.text ?? title}>
        {/* Whether this is the newest version is only known after somebody asked. */}
        <Row
          inside title={title} end={newer ? newer.end : <Button busy={busy} onClick={look}>Check for updates</Button>}
          text={<Says problem={newer ? (newer.tone === 'fail' ? newer.text : '') : problem}>{newer?.text ?? (busy ? LOOKS : newest ? NEWEST : UPDATES)}</Says>}
        />
        <Row
          inside title="Free software"
          text={<>
            Under the licence GPL-3.0. Here is its <a href={SOURCE} target="_blank" rel="noreferrer" className={link}>source code</a>, and this is what
            NodeDesk knows about you: <a href={PRIVACY} target="_blank" rel="noreferrer" className={link}>privacy</a>.
          </>}
        />
        <Report folder={folder} />
        <Way inside title="Licences" onClick={onLicences} />
      </Fold>
    </div>
  )
}

type SettingProps = { label: string; hint: string; on: boolean; change: (on: boolean) => Promise<unknown> }

/** A switch that says itself when it did not work. */
function Setting({ label, hint, on, change }: SettingProps) {
  const { problem, attempt } = useAttempt()
  return <Switch inside label={label} hint={<Says problem={problem}>{hint}</Says>} on={on} onChange={on => attempt(() => change(on))} />
}

/** The second line of a row. This page is long, so what went wrong stands where somebody pressed. A change is read out. */
function Says({ problem, children }: { problem: string; children: ReactNode }) {
  return <span role="status" className={`break-words ${problem ? 'text-fail' : ''}`}>{problem || children}</span>
}
