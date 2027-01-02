import { useEffect, useState } from 'react'
import {
  ArrowDown, ArrowDownToLine, ArrowUpRight, ChevronDown, Github, HeartHandshake, Laptop, LockKeyhole, Menu, Mic,
  Monitor, PackageCheck, ShieldCheck, Smartphone, UserRoundCheck, X,
} from 'lucide-react'
import Devices from '../sections/Devices'

const repo = 'https://github.com/berkkarabacak/nodedesk'
const version = '2.25.0'
const release = `${repo}/releases/download/v${version}/`
const windows = release + 'NodeDesk-Setup-x64.exe'
const android = release + 'NodeDesk-Android.apk'
const docs = repo + '/blob/main/docs/'
const links = [['Setup guide', '#setup'], ['Downloads', '#downloads'], ['FAQ', '#faq']]

function Brand() {
  return <a href="#top" className="brand"><img src="./mark.svg" width="37" height="37" alt="" />NodeDesk</a>
}

function Header() {
  const [open, setOpen] = useState(false)
  return <header onKeyDown={event => { if (event.key === 'Escape') setOpen(false) }}>
    <nav className="wrap" aria-label="Main">
      <Brand />
      <div id="navigation" className={open ? 'navlinks expanded' : 'navlinks'}>
        {links.map(([label, href]) => <a key={href} href={href} onClick={() => setOpen(false)}>{label}</a>)}
      </div>
      <a className="github" href={repo}><Github size={19} />GitHub <ArrowUpRight size={15} /></a>
      <button className="menu" aria-label={open ? 'Close menu' : 'Open menu'} aria-controls="navigation" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? <X /> : <Menu />}
      </button>
    </nav>
  </header>
}

function ForWindows() {
  return <a className="primary" href={windows}>
    <svg aria-hidden="true" viewBox="0 0 21 21" fill="currentColor" width="19" height="19"><path d="M0 0h9.7v9.7H0zm11.3 0H21v9.7h-9.7zM0 11.3h9.7V21H0zm11.3 0H21V21h-9.7z"/></svg>
    Download for Windows
  </a>
}

function ForAndroid() {
  return <a className="secondary" href={android}><Smartphone size={19}/>Download for Android</a>
}

function Hero() {
  return <section className="wrap hero" aria-labelledby="headline">
    <div className="intro">
      <div className="kicker"><span className="dot"/> Free &amp; open source</div>
      <h1 id="headline">Your desktop,<br/><em>wherever you are.</em></h1>
      <p>See and control your Windows PC from your phone or another PC. Install NodeDesk on both, sign in with the same Google account, and you are connected.</p>
      <div className="actions"><ForWindows/><ForAndroid/></div>
      <div className="meta">No code to type <span>·</span> Nothing else to install <span>·</span> <a href="#downloads">Which file do I need? <ArrowDown size={13}/></a></div>
    </div>
    <Devices />
  </section>
}

const features = [
  [PackageCheck, 'One app per device', 'No other program, no router settings.'],
  [UserRoundCheck, 'Sign in, and that is it', 'Your devices find each other by themselves.'],
  [Laptop, 'Closed lid, open desk', 'Leave the laptop plugged in and signed in.'],
  [Mic, 'Offline voice control', 'Switch windows and take notes with a headset.'],
] as const

const guides = {
  phone: {
    title: 'Your first connection',
    intro: 'It takes a few minutes, and you do it once. Both devices need an internet connection. They can be in the same room or in different countries.',
    steps: [
      ['Sign in on the PC', <>Run <a href={windows}>NodeDesk-Setup-x64.exe</a> on the PC you want to control. Open NodeDesk and choose <strong>Sign in with Google</strong>.</>],
      ['Sign in on the phone', <>Install the <a href={android}>Android app</a>. Tap <strong>Sign in with Google</strong> and pick the same account.</>],
      ['Use your PC', <>Your PC is in the list on the phone. Tap it, and its screen appears. Your phone then works like the touchpad of a laptop.</>],
    ],
  },
  pc: {
    title: 'Your first connection',
    intro: 'The same Windows file does both: it lets your devices in, and it controls your other PCs.',
    steps: [
      ['Install NodeDesk on both PCs', <>Run <a href={windows}>NodeDesk-Setup-x64.exe</a> on each PC and open NodeDesk.</>],
      ['Sign in on both', <>Choose <strong>Sign in with Google</strong> on each PC and pick the same account.</>],
      ['Use your PC', <>Each PC shows the other one in its list. Choose <strong>Connect</strong>, and its screen appears in the NodeDesk window. The pointer there goes straight to the place where yours is.</>],
    ],
  },
  voice: {
    title: 'Control Windows by voice',
    intro: 'For the PC in front of you. It understands English commands, answers through your headphones, and works without the internet.',
    steps: [
      ['Set up your headset', <>Make it the default microphone and speaker in Windows. The speech model is already in the <a href={windows}>Windows app</a>.</>],
      ['Start voice control', <>Open <strong>Settings → Voice control</strong> in NodeDesk and press <strong>Ctrl+Alt+F9</strong>. Wait for the greeting. Say “Computer list windows”, then “Computer switch one”.</>],
      ['Keep your hands free', <>Say “Computer help” for examples, or “Computer take a note”. Say <strong>“Stop listening”</strong> to switch the microphone off. <a href={docs + 'voice.md'}>All voice commands</a></>],
    ],
  },
} as const

type Mode = keyof typeof guides
const modes = [
  ['phone', Smartphone, 'From my phone'],
  ['pc', Monitor, 'From another PC'],
  ['voice', Mic, 'By voice'],
] as const

function asked(): Mode {
  const mode = new URLSearchParams(location.search).get('mode')
  return modes.find(([name]) => name === mode)?.[0] ?? 'phone'
}

function Guide() {
  const [mode, setMode] = useState<Mode>(asked)
  useEffect(() => {
    if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView({ behavior: 'instant' })
  }, [])
  const { title, intro, steps } = guides[mode]
  return <section className="wrap section guide" id="setup" aria-labelledby="guide-title">
    <div>
      <div className="kicker">Setup guide</div>
      <h2 id="guide-title">{title}</h2>
      <p>{intro}</p>
      <div className="switch" role="group" aria-label="Choose a setup guide">
        {modes.map(([name, Icon, label]) =>
          <button key={name} aria-pressed={mode === name} onClick={() => setMode(name)}><Icon size={18}/>{label}</button>)}
      </div>
      <div className="guide-actions"><ForWindows/></div>
    </div>
    <ol className="steps" aria-live="polite">
      {steps.map(([heading, body], i) => <li key={heading}>
        <span aria-hidden="true">{i+1}</span><div><h3>{heading}</h3><p>{body}</p></div>
      </li>)}
    </ol>
  </section>
}

function Downloads() {
  return <section className="download-band" id="downloads">
    <div className="wrap section downloads">
      <div>
        <div className="kicker">Downloads</div>
        <h2>Get NodeDesk</h2>
        <p>The PC you want to control needs the Windows app. The device you hold needs the app that fits it.</p>
        <a className="source" href={repo + '/releases'}>All releases on GitHub <ArrowUpRight size={16}/></a>
      </div>
      <div className="formats">
        <div className="win">
          <div><h3>Windows</h3><p>Windows 10 or 11, 64-bit · {version}</p></div>
          <a className="primary" href={windows}><ArrowDownToLine size={18}/>Download .exe</a>
        </div>
        <div className="win">
          <div><h3>Android</h3><p>Android 9 or later · {version}</p></div>
          <a className="primary" href={android}><ArrowDownToLine size={18}/>Download .apk</a>
        </div>
        <p className="check"><ShieldCheck size={17}/> Windows and Android warn because the files are not signed with a public certificate yet. <a href={release + 'SHA256SUMS.txt'}>Compare the checksum</a></p>
        <p className="other">There is no app for iPhone, Mac or Linux yet.</p>
      </div>
    </div>
  </section>
}

const questions = [
  ['Is NodeDesk really free?', <>Yes. It is open source under the <a href={repo + '/blob/main/LICENSE'}>GNU GPLv3</a>. There is no subscription.</>],
  ['Why do I sign in with Google?', <>So that your devices know each other without a code. NodeDesk keeps the list of your devices and your settings in a hidden folder of your own Google account. It sees only this folder and your e-mail address: no files, no mail, no contacts. NodeDesk has no server of its own. Read more about <a href="privacy.html">privacy</a> and <a href={docs + 'security.md'}>security</a>.</>],
  ['Can I reach my laptop when nobody is there?', <>Yes. Leave it plugged in, online and signed in to Windows. NodeDesk keeps it awake and starts with Windows. After a restart, somebody has to sign in to Windows once. If the laptop sleeps, NodeDesk tries to wake it when you open it. That needs another device of yours in the same network, and it does not work with every laptop. Try it before you travel.</>],
  ['Can I close the lid?', <>On many laptops, while they are plugged in. If Windows would go to sleep, NodeDesk shows a hint with a button that changes this. Since 2.25.0 the picture is fast then too: when no screen is lit, NodeDesk gives Windows <a href={docs + 'virtual-screen.md'}>one that is not really there</a>.</>],
  ['Does it work from another network?', <>Yes. The two devices look for a direct way to each other. If their networks do not allow one, a public server passes the encrypted data on. It cannot read it. The picture can be slower then.</>],
  ['Who can connect to my PC?', <>Only devices that are signed in to NodeDesk with your Google account. Your PC shows a message when one is added, and you can remove each of them. Whoever gets into your Google account can add a device, so protect it with <a href="https://myaccount.google.com/signinoptions/twosv">two-step verification</a>.</>],
  ['How do I stop access?', <>Open NodeDesk on the PC. <strong>End connection</strong> stops the running connection. If several devices are there, <strong>Disconnect</strong> lets you choose which one leaves. <strong>Remove</strong> in the menu of a device signs it out. <strong>Allow connections to this PC</strong> under <strong>Settings</strong> turns everything off.</>],
  ['Can somebody at the PC watch what I do?', <>Not if you choose <strong>Black screen there</strong>, in the toolbar of the phone or under <strong>More</strong> on a PC. You still see everything. Any key pressed at that PC shows its screen again, so it is no lock.</>],
  ['Can I help a friend with their PC?', <>Not with this version. It connects the devices of one Google account. Do not sign in with your account on somebody else’s PC.</>],
  ['Can I use my PC from a computer without NodeDesk?', <>Yes, since 2.23.0, in a browser. On the PC, turn on <strong>Allow control from a browser</strong> under <strong>Settings</strong>. Then open <a href="control/">this page</a> on the other computer and sign in with the same Google account. It ends when you close the page, and after an hour at most. Do it only on computers that you trust, and read <a href={docs + 'security.md#control-from-a-browser'}>what it means</a>.</>],
  ['Can I use a PC that is locked?', <>Yes, since 2.22.0. Open NodeDesk once on that PC and choose <strong>Yes</strong> when Windows asks. Then you see its lock screen and unlock it with its PIN or password. Programs that run as administrator, such as the Task Manager, work too. You can turn off both under <strong>Settings</strong>. Read <a href={docs + 'security.md#the-lock-screen'}>what that means</a>.</>],
  ['How do I use the mouse and the keyboard from my phone?', <>Your phone works like the touchpad of a laptop. Move the pointer with one finger and tap to click. Tap with two fingers for a right-click, and drag with two fingers to scroll. If you would rather tap on the picture itself, choose <strong>Touch</strong> in the toolbar. The keyboard of your phone opens by itself when you tap a field for text on the PC. From another PC there is nothing to choose: the pointer goes straight to the place where yours is.</>],
  ['Can I copy and paste between the devices?', <>Yes, text and pictures in both directions while you are connected, and between two PCs also files and folders. What you copied on your PC just before you connected can be pasted, too. What a password manager marks as private stays where it is. <strong>Share the clipboard</strong> in the settings turns this off.</>],
  ['Can I open several PCs at once?', <>Yes, on a PC. Each one gets a tab in the window of NodeDesk, and one click changes from one to the other. The others stay connected and wait. On the phone you see one PC at a time.</>],
  ['Can several devices use one PC at the same time?', <>Yes, up to eight of your devices. Each one gets its own picture, and nobody has to leave when the next one comes. All of them move the same pointer, so take turns. The PC shows who is there, and can send away each one alone.</>],
  ['Can I send files?', <>Yes. Tap <strong>Send files</strong> on the phone, or drop files or whole folders on the name of a PC in NodeDesk. In Windows you can also right-click them and choose the other PC, on Windows 11 under <strong>Show more options</strong>. You do not have to open its screen. If the connection breaks, they go on where they stopped, and from a PC they wait for another PC that is off. To get files on a PC, click them on the PC you control and press <strong>Get files</strong>. On the phone, copy them there and tap <strong>Save</strong>. They land in the Downloads folder. Folders go only from one PC to another, and saving on the phone needs Android 10 or later.</>],
  ['Can an AI do something for me on the PC?', <>Yes, if you want. Turn on the <strong>AI helper</strong> on the PC under <strong>Settings</strong> and paste your own key from Anthropic, OpenAI or Google. Or rent a computer for <a href={docs + 'skycua.md'}>SkyCUA</a>, a free AI. Then write or say on your phone what you want, and watch the AI do it. You pay that company for it, and pictures of the screen go there while it works. It can make mistakes, so read <a href={docs + 'security.md#the-ai-helper'}>what to think of</a> first.</>],
  ['Can I control the laptop with just a headset?', <>Yes, with fixed English commands: open programs, switch windows, read selected text, take short notes. It does not listen until you start it. <a href="?mode=voice#setup">See the voice guide</a>.</>],
  ['Can I use my microphone on the other PC?', <>Yes. While your phone shows this PC, the programs there hear your phone in place of the PC’s own microphone. The first time, NodeDesk and Android ask you. After that it is on by itself, like the microphone of a laptop, and a green dot shows it. To turn it off, also for later connections, tap the dot and choose <strong>Turn off</strong>. <a href="privacy.html#microphone">More about this</a>. Windows needs a virtual microphone for this. If the PC has none, NodeDesk sets one up with one button, and Windows asks for a yes at the PC. To write with your voice, tap <strong>Speak to type</strong> on the phone: it types on the PC what you say. For two PCs in the same private network, NodeDesk can open Windows Remote Desktop with your microphone. You find it under <strong>Settings</strong>. The other PC needs Windows Pro, Enterprise, Education or Server.</>],
  ['How do I get new versions?', <>On the PC, NodeDesk installs them by itself while nobody uses it. On the phone, NodeDesk says when there is one, and you tap Update. If yours is older than 2.0.0-preview.13, download the new file from this page once and install it over the old app. You stay signed in.</>],
  ['Why do Windows and Android warn me?', <>The files are not signed with a public certificate yet. Download them only from this page or from GitHub, and compare the checksum. <a href={repo + '/issues'}>Report problems on GitHub</a>, but leave out personal information.</>],
] as const

export default function Home() {
  return <div id="top">
    <a className="skip" href="#setup">Skip to setup</a>
    <Header/>
    <main>
      <Hero/>
      <ul className="wrap perks">{features.map(([Icon,title,copy]) => <li key={title}><Icon size={24}/><div><h3>{title}</h3><p>{copy}</p></div></li>)}</ul>
      <Guide/>
      <Downloads/>
      <section className="wrap section faq" id="faq">
        <div><div className="kicker">FAQ</div><h2>Common questions</h2>
          <a className="source" href={repo + '/issues'}><HeartHandshake size={19}/>Get help on GitHub<ArrowUpRight size={16}/></a>
        </div>
        <div>{questions.map(([title,body]) => <details key={title}><summary>{title}<ChevronDown size={19}/></summary><p>{body}</p></details>)}</div>
      </section>
    </main>
    <footer className="wrap"><Brand/><p>Free remote desktop for everyone.</p>
      <a href={docs + 'security.md'}><LockKeyhole size={14}/>Security</a><a href="privacy.html">Privacy</a><a href={repo + '/blob/main/LICENSE'}>GPLv3</a><a href={repo + '/blob/main/THIRD_PARTY_NOTICES.md'}>Licences</a><a href={repo}><Github size={16}/>GitHub</a>
    </footer>
  </div>
}
