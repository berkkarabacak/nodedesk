import { getVersion } from '@tauri-apps/api/app'
import { ChevronRight, Mic, Monitor, Sparkles, type LucideIcon } from 'lucide-react'
import { useEffect, useState, type ReactNode } from 'react'
import { useAttempt } from '../components/attempt'
import { Button, card, Page, Question, Switch } from '../components/parts'
import { account, admin, helper, PRIVACY, thisPc, type Remote } from '../lib/remote'

const SOURCE = 'https://github.com/berkkarabacak/nodedesk'

type Props = { remote: Remote | null; onBack: () => void; onOpen: (page: 'helper' | 'voice' | 'desktop' | 'licences') => void }

export default function Settings({ remote, onBack, onOpen }: Props) {
  const { problem, attempt } = useAttempt()
  const [version, setVersion] = useState('')
  const [helping, setHelping] = useState(false)
  const [reaching, setReaching] = useState(false)
  const [asked, setAsked] = useState(false)
  /** What is shown is what really holds, also after something went wrong. */
  const reach = (on: boolean) => admin.change(on).finally(async () => setReaching(await admin.status()))
  useEffect(() => {
    void getVersion().then(setVersion, () => {})
    void helper.status().then(({ on }) => setHelping(on), () => {})
    void admin.status().then(setReaching, () => {})
  }, [])

  return (
    <Page title="Settings" onBack={onBack}>
      {remote?.account.state === 'in' && <Account email={remote.account.email} />}
      {remote && (
        <Group title="This PC">
          <Switch
            label="Allow connections to this PC" hint="When this is off, no device can connect. Your devices stay in the list."
            on={remote.access} onChange={on => attempt(() => thisPc.access(on))}
          />
          <Switch
            label="Start with Windows" hint="When Windows starts, NodeDesk waits next to the clock for your devices."
            on={remote.startWithWindows} onChange={on => attempt(() => thisPc.settings(remote.keepAwake, on))}
          />
          <Switch
            label="Stay awake while plugged in" hint="Your devices cannot use a PC that is asleep or locked. Many laptops lock themselves when the screen goes off. With the lid closed, NodeDesk keeps the screen on, so the PC stays unlocked."
            on={remote.keepAwake} onChange={on => attempt(() => thisPc.settings(on, remote.startWithWindows))}
          />
          <Switch
            label="Control programs that run as administrator" hint="Your devices can then click and type in windows such as the Task Manager. Windows asks for your approval here."
            on={reaching} onChange={on => (on ? setAsked(true) : attempt(() => reach(false)))}
          />
          <Entry
            icon={Sparkles} label="AI helper" onClick={() => onOpen('helper')}
            hint={`${helping ? 'On.' : 'Off.'} Say what you want done on this PC, and an AI does it while you watch.`}
          />
        </Group>
      )}
      {asked && (
        <Question
          title="Control programs that run as administrator?"
          text="A small part of NodeDesk then runs as administrator while a device is connected. Other programs in your Windows account could misuse it to get the same rights, so turn this on only if you need it. It counts from the next connection on. The lock screen, permission questions and the AI helper stay without it."
          no="Cancel" yes="Turn on" doing="Waiting for Windows…" action={() => reach(true)} onClose={() => setAsked(false)}
        />
      )}
      {problem && <p role="alert" className="px-1 text-fail">{problem}</p>}
      <Group title="More tools">
        <Entry icon={Mic} label="Voice control" hint="Use this PC with spoken English commands." onClick={() => onOpen('voice')} />
        <Entry icon={Monitor} label="Windows Remote Desktop" hint="Open a connection with the program that is part of Windows." onClick={() => onOpen('desktop')} />
      </Group>
      <Group title="About">
        <div className="px-5 py-3.5">
          <p className="font-medium">NodeDesk {version}</p>
          <p className="mt-0.5 text-[13px] text-quiet">
            Free software under the licence GPL-3.0. Here is its{' '}
            <a href={SOURCE} target="_blank" rel="noreferrer" className="text-accent hover:underline">source code</a>, and this is what NodeDesk knows about you:{' '}
            <a href={PRIVACY} target="_blank" rel="noreferrer" className="text-accent hover:underline">privacy</a>.
          </p>
        </div>
        <Entry label="Licences" onClick={() => onOpen('licences')} />
      </Group>
    </Page>
  )
}

function Account({ email }: { email: string | null }) {
  const [asked, setAsked] = useState(false)
  return (
    <Group title="Account">
      <div className="flex items-center gap-6 px-5 py-3.5">
        <div className="mr-auto min-w-0">
          <p className="break-words font-medium">{email ?? 'Your Google account'}</p>
          <p className="mt-0.5 text-[13px] text-quiet">Signed in with Google.</p>
        </div>
        <Button onClick={() => setAsked(true)}>Sign out</Button>
      </div>
      {asked && (
        <Question
          title="Sign out on this PC?"
          text="This PC cannot be controlled and cannot control your other devices until somebody signs in here again. The other devices stay signed in."
          no="Stay signed in" yes="Sign out" doing="Signing out…" action={account.signOut} onClose={() => setAsked(false)}
        />
      )}
    </Group>
  )
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title}>
      <h2 className="mb-2 px-1 font-semibold text-quiet">{title}</h2>
      <div className={`${card} divide-y divide-line overflow-hidden`}>{children}</div>
    </section>
  )
}

function Entry({ icon: Icon, label, hint, onClick }: { icon?: LucideIcon; label: string; hint?: string; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className="flex w-full items-center gap-4 px-5 py-3.5 text-left hover:bg-line focus-visible:-outline-offset-2">
      {Icon && <Icon aria-hidden="true" size={18} className="shrink-0 text-quiet" />}
      <span className="flex-1">
        <span className="block font-medium">{label}</span>
        {hint && <span className="mt-0.5 block text-[13px] text-quiet">{hint}</span>}
      </span>
      <ChevronRight aria-hidden="true" size={17} className="shrink-0 text-quiet" />
    </button>
  )
}
