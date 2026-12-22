import { useEffect, useRef, useState } from 'react'
import {
  ArrowDown, ArrowDownToLine, ChevronLeft, ChevronRight, Images, ArrowUpRight, Check, ChevronDown, CircleHelp,
  Copy, Fingerprint, Github, HeartHandshake, Laptop, Link2, LockKeyhole,
  Menu, Mic, Monitor, Network, PackageOpen, ShieldCheck, X,
} from 'lucide-react'
import Devices from '../sections/Devices'

const repo = 'https://github.com/berkkarabacak/nodedesk'
const release = repo + '/releases/download/v1.8.0-preview.1/'
const setup = release + 'NodeDesk-Setup-x64.exe'
const platform = 'Windows x64'
const invite = 'https://berkkarabacak.github.io/nodedesk/?help=1#setup'
const assets = repo + '/releases/download/v1.3.0/NodeDesk_1.3.0_'
const links = [['Setup guide', '#setup'], ['Downloads', '#downloads'], ['FAQ', '#faq']]

function Brand() {
  return <a href="#top" className="brand"><img src="./mark.svg" width="37" height="37" alt="" />NodeDesk</a>
}

const screens = [
  ['first-run', 'Choose a role', 'Choose Control my computers on the helper’s PC. On the other PC, choose Allow this computer to be controlled.'],
  ['computers', 'Find the other PC', 'The helper selects Pair next to the right computer and reads out the four-digit PIN.'],
  ['approve', 'Approve the connection', 'The person sharing their PC enters the PIN. After approval, the helper clicks Connect.'],
] as const

function Tour() {
  const dialog = useRef<HTMLDialogElement>(null)
  const [page, setPage] = useState(0)
  const [file, title, copy] = screens[page]
  function next() {
    if (page === screens.length - 1) dialog.current?.close()
    else setPage(page + 1)
  }
  return <>
    <button className="tour-link" onClick={() => { setPage(0); dialog.current?.showModal() }}>
      <Images size={17}/>See private network setup
    </button>
    <dialog ref={dialog} aria-labelledby="screen-title" className="tour">
      <div className="tour-head">
        <span className="kicker">Private network · {page + 1} / {screens.length}</span>
        <button aria-label="Close tour" onClick={() => dialog.current?.close()}><X size={21}/></button>
      </div>
      <img src={`./${file}.png`} width="1140" height="1029" loading="lazy" alt={`NodeDesk preview with sample devices. ${title}`} />
      <div aria-live="polite"><h3 id="screen-title">{title}</h3><p>{copy}</p></div>
      <div className="tour-foot">
        <button disabled={page === 0} onClick={() => setPage(page - 1)}><ChevronLeft size={18}/>Back</button>
        <button onClick={next}>{page === screens.length - 1 ? 'Done' : 'Next'}<ChevronRight size={18}/></button>
      </div>
    </dialog>
  </>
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

function Download() {
  return <a className="primary" href={setup}>
    <svg aria-hidden="true" viewBox="0 0 21 21" fill="currentColor" width="19" height="19"><path d="M0 0h9.7v9.7H0zm11.3 0H21v9.7h-9.7zM0 11.3h9.7V21H0zm11.3 0H21V21h-9.7z"/></svg>
    Download for Windows
  </a>
}

function Share() {
  const [status, setStatus] = useState<'idle'|'copied'|'manual'>('idle')
  useEffect(() => {
    if (status !== 'copied') return
    const timer = window.setTimeout(() => setStatus('idle'), 3200)
    return () => window.clearTimeout(timer)
  }, [status])
  async function share() {
    try {
      await navigator.clipboard.writeText(invite)
      setStatus('copied')
    } catch {
      setStatus('manual')
    }
  }
  return <div className="share">
    <button className="secondary" onClick={share} aria-live="polite">
      {status === 'copied' ? <><Check size={18} />Link copied</> : <><Link2 size={19}/>Share with a friend</>}
    </button>
    {status === 'manual' && <label className="copy"><Copy size={15}/> Copy this link
      <input value={invite} readOnly onFocus={e => e.target.select()} onClick={e => e.currentTarget.select()} />
      <button aria-label="Dismiss" onClick={() => setStatus('idle')}><X size={16}/></button>
    </label>}
  </div>
}

function Hero() {
  return <section className="wrap hero" aria-labelledby="headline">
    <div className="intro">
      <div className="kicker"><span className="dot"/> Free &amp; open source · Windows preview</div>
      <h1 id="headline">Your desktop,<br/><em>wherever you are.</em></h1>
      <p>Connect to your PC with the microphone and clipboard built into Windows Remote Desktop. Reach your laptop from another network with My computers, or help a friend with a one-time code.</p>
      <div className="actions"><Download/><Share/></div>
      <div className="meta">{platform} <span>·</span> Unsigned preview <span>·</span> <a href="#downloads">Other platforms <ArrowDown size={13}/></a></div>
    </div>
    <Devices />
  </section>
}

const features = [
  [PackageOpen, 'One Windows installer', 'Use built-in RDP without extra apps.'],
  [Fingerprint, 'Your own computers', 'Sign in and pair each PC once.'],
  [Network, 'Help a friend', 'Use a one-time code and approval.'],
  [Mic, 'Offline voice control', 'Switch windows and take notes by voice.'],
] as const

function NetworkHelp() {
  return <details className="network">
    <summary><CircleHelp size={17}/> Already on a private network? <ChevronDown size={17}/></summary>
    <p>Use Windows RDP for microphone and clipboard sharing. For Moonlight streaming on a trusted LAN or VPN, choose Advanced LAN. You can pair them without signing in to Tailscale. The optional LAN agent has separate file and terminal permissions.</p>
    <Tour/>
  </details>
}

function Guide() {
  const [mode, setMode] = useState<'rdp' | 'mine' | 'helper' | 'friend' | 'voice'>(() => {
    const query = new URLSearchParams(location.search)
    if (query.get('mode') === 'voice') return 'voice'
    if (query.get('help') === '1') return 'friend'
    return query.get('mode') === 'mine' ? 'mine' : 'rdp'
  })
  useEffect(() => {
    if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView({ behavior: 'instant' })
  }, [])
  const steps = mode === 'voice' ? [
    ['Set up your headset', <>Run <a href={setup}>NodeDesk-Setup-x64.exe</a> on the Windows PC you want to control. Set your headset as the default microphone and audio output. The English speech model is included.</>],
    ['Start voice control', <>On the main NodeDesk screen, press <strong>Ctrl+Alt+F9</strong>. Wait for the greeting. Say “Computer list windows”, listen to the choices, then say “Computer switch one”.</>],
    ['Keep your hands free', <>Say “Computer help” for examples. Try “Computer take a note” and follow the spoken prompts. Say <strong>“Stop listening”</strong> to release the mic. <a href={repo + '/blob/main/docs/voice.md'}>All voice commands</a></>],
  ] as const : mode === 'rdp' ? [
    ['Enable Remote Desktop', <>On the PC you’ll control, open <strong>Settings → System → Remote Desktop</strong> and turn it on. It needs Windows Pro, Enterprise, Education or Server. Windows Home can be the PC you connect from.</>],
    ['Enter the PC name', <>Run <a href={setup}>NodeDesk-Setup-x64.exe</a> on your local PC. Open <strong>Windows Remote Desktop</strong> on the first screen. Enter the remote PC’s name or private IPv4 address. You can also choose an online PC from your existing list.</>],
    ['Choose what to share', <>Select <strong>Use my microphone</strong> or <strong>Share clipboard</strong>, or both. Click <strong>Open Remote Desktop</strong>. Verify the address in Windows, approve your choices and sign in. Close the Remote Desktop window to disconnect.</>],
  ] as const : mode === 'mine' ? [
    ['Sign in on both PCs', <>Run <a href={setup}>NodeDesk-Setup-x64.exe</a> on each Windows PC. Choose <strong>Install Tailscale &amp; sign in</strong> and approve the Windows prompt. Use the same personal account in both browsers.</>],
    ['Allow access on your laptop', <>On the PC you want to control, click <strong>Allow access</strong>, then <strong>Enable hosting</strong>. Approve Sunshine setup. Leave the laptop awake with a working display.</>],
    ['Pair once, then connect', <>On your other PC, click <strong>Pair</strong>. Enter the four digits on the laptop and choose <strong>Approve pairing</strong>. Close the Moonlight confirmation. Next time, just select <strong>Connect</strong> in My computers.</>],
  ] as const : mode === 'friend' ? [
    ['Open Internet support', <>Run <a href={setup}>NodeDesk-Setup-x64.exe</a> and choose <strong>Internet support</strong> on the first screen. You can skip the separate host setup.</>],
    ['Give your helper a code', <>Select <strong>Create one-time code</strong> and send it privately to someone you trust. They have five minutes to enter it. Your screen stays private until you approve.</>],
    ['Decide what to share', <>Compare the six digits over a call. If they match, choose <strong>Share view only</strong> or <strong>Allow remote control</strong>. Pick a screen and confirm. Use <strong>Stop sharing</strong> at any time.</>],
  ] as const : [
    ['Install on both PCs', <>Use the <a href={setup}>same Windows installer</a>. Both of you choose <strong>Internet support</strong> on the first screen. Your friend can be on a different Wi-Fi network.</>],
    ['Enter their code', <>Your friend clicks <strong>Create one-time code</strong>. Paste it under <strong>I’m helping</strong> and choose <strong>Connect</strong>.</>],
    ['Check the six digits', <>Read the number to your friend over a call. If it matches, they can share a window or let you control their PC. Click <strong>Disconnect</strong> when you finish.</>],
  ] as const
  return <section className="wrap section guide" id="setup" aria-labelledby="guide-title">
    <div>
      <div className="kicker">Setup guide</div>
      <h2 id="guide-title">{mode === 'voice' ? 'Control Windows by voice' : 'Your first connection'}</h2>
      <p>{mode === 'voice' ? 'Use English commands and hear replies through your headphones. For a remote laptop, enable microphone sharing before connecting with RDP, then start voice control in NodeDesk inside that remote session.' : mode === 'rdp' ? 'On the same LAN or an existing private network, install NodeDesk on your local PC only. The remote PC uses Windows itself. No additional driver, VPN installation or NodeDesk account is needed.' : mode === 'mine' ? 'Set up your laptop before you leave home. Your personal connection uses Tailscale and works independently of the support relay.' : 'You can skip sign-in for one-time support. The temporary test relay may go offline.'}</p>
      <div className="switch" role="group" aria-label="Choose a setup guide">
        <button aria-pressed={mode === 'rdp'} onClick={() => setMode('rdp')}><Monitor size={18}/>Windows RDP</button>
        <button aria-pressed={mode === 'mine'} onClick={() => setMode('mine')}><Network size={18}/>My PCs</button>
        <button aria-pressed={mode === 'helper'} onClick={() => setMode('helper')}><Laptop size={18}/>I’m helping</button>
        <button aria-pressed={mode === 'friend'} onClick={() => setMode('friend')}><Monitor size={18}/>I need help</button>
        <button className="voice-guide" aria-pressed={mode === 'voice'} onClick={() => setMode('voice')}><Mic size={18}/>Voice control</button>
      </div>
      {mode !== 'voice' && <NetworkHelp/>}
      <div className="guide-actions">{mode === 'helper' ? <Share/> : <Download/>}</div>
    </div>
    <ol className="steps" aria-live="polite">
      {steps.map(([title, body], i) => <li key={title}>
        <span aria-hidden="true">{i+1}</span><div><h3>{title}</h3><p>{body}</p></div>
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
        <p>Windows RDP uses the built-in Windows client. The same installer includes offline English voice control, Moonlight, Sunshine setup and WebView2. My computers can download Tailscale with your approval.</p>
        <a className="source" href={repo + '/releases'}>All releases on GitHub <ArrowUpRight size={16}/></a>
      </div>
      <div className="formats">
        <div className="win">
          <div><h3>Windows <span>Preview</span></h3><p>{platform} · 1.8.0-preview.1 · Unsigned EXE</p></div>
          <a className="primary" href={setup}><ArrowDownToLine size={18}/>Download .exe</a>
        </div>
        <p className="check"><ShieldCheck size={17}/> Windows may warn about the publisher. <a href={release + 'SHA256SUMS.txt'}>SHA-256 checksum</a></p>
        <div className="os"><div><h3>macOS</h3><p>Apple silicon · Controller only · v1.3.0</p></div>
          <a href={assets + 'aarch64.dmg'}>.dmg <ArrowDownToLine size={16}/></a>
        </div>
        <div className="os"><div><h3>Linux</h3><p>x86-64 · v1.3.0</p></div>
          <a href={assets + 'amd64.deb'}>.deb <ArrowDownToLine size={16}/></a>
          <a href={assets + 'amd64.AppImage'}>AppImage <ArrowDownToLine size={16}/></a>
        </div>
        <p className="other">My computers and Internet support are Windows preview features. macOS and Linux controllers need <a href="https://moonlight-stream.org/">Moonlight</a>. Linux hosting requires Sunshine.</p>
      </div>
    </div>
  </section>
}

const questions = [
  ['Is NodeDesk really free?', <>Yes. NodeDesk is free and open source under the <a href={repo + '/blob/main/LICENSE'}>GNU GPLv3</a>. There is no NodeDesk subscription. My computers uses an external Tailscale account subject to <a href="https://tailscale.com/terms">its terms</a>. Direct Windows RDP, one-time support and Advanced LAN work without that account. <a href={repo + '/tree/v1.8.0-preview.1'}>View the Windows preview source</a>.</>],
  ['Can I control my laptop with just a headset?', <>After starting voice control, say “Computer help”. NodeDesk understands fixed English commands. It can open apps, switch windows, read selected text, use supported navigation controls and save short notes. The microphone is off by default. “Computer pause” keeps it on for resume. “Stop listening” turns it off. Anyone nearby can speak commands. <a href="?mode=voice#setup">See the voice setup guide</a>.</>],
  ['Can I reach my laptop when nobody is there?', <>Yes, once you have paired the computers. Keep the host powered, awake, online and running Sunshine. Online means Tailscale can see the PC. If Connect fails, check the host service and display, then try Pair again. You can enable Tailscale after Windows sign-out in the laptop settings. Test after reboot before relying on it.</>],
  ['Can I copy and paste between PCs?', <>Choose <strong>Share clipboard</strong> in Windows Remote Desktop and allow it in the Windows prompt. Existing clipboard contents and files can be shared in either direction. Clear sensitive items first. In a My computers stream, <strong>Sync text both ways</strong> shares only newly copied plain text up to 60 KiB after approval.</>],
  ['Can I use my microphone in a remote call?', <>Choose <strong>Windows Remote Desktop</strong>, check <strong>Use my microphone</strong> before connecting and allow microphone access in Windows. The remote app can then use the redirected microphone if Windows policy permits. No separate audio driver is required for RDP. This is a separate connection from Moonlight streaming and one-time support.</>],
  ['Does Windows RDP work over the internet?', <>The other PC must be reachable on a trusted private network. Keep port 3389 closed on your router. From another network, use an existing VPN or an online PC from your Tailscale list. The remote screen may lock during the session. See <a href="https://learn.microsoft.com/en-us/windows-server/remote/remote-desktop-services/remotepc/remote-desktop-allow-access">Microsoft’s host setup guide</a>.</>],
  ['Can I close the lid?', <>Set Windows to do nothing when you close the lid while plugged in. Keep NodeDesk open and enable idle sleep prevention under <strong>Laptop and sign-out settings</strong>. Some laptops lose their display and need an optional virtual display driver. Test your hardware before travelling.</>],
  ['Can I help someone in another city?', <>Yes. Both Windows PCs use an outbound connection to a relay. The app finds the test relay automatically. A code works for one helper for five minutes. The session can last up to one hour. Create a fresh code to reconnect.</>],
  ['What if the relay is offline?', <>The preview uses a temporary test server. If it disconnects, try again later. To use a <a href={repo + '/blob/main/docs/internet-support.md'}>self-hosted relay</a>, open <strong>Relay settings</strong> on both PCs and enter the same trusted HTTPS address.</>],
  ['What can the other person do?', <>View only lets someone see the screen or window you select. Remote control lets them use your mouse and keyboard, open apps and change files. It requires one active monitor and the entire screen. Keep both PCs awake and signed in. Only grant access to someone you know and trust.</>],
  ['How do I stop access?', <>For RDP, close the Remote Desktop window to disconnect and turn off Remote Desktop on the host if you no longer need it. For My computers, select <strong>Revoke all pairings on this PC</strong> on the host. This also removes LAN clients. Existing Sunshine users can revoke devices in Sunshine. Uninstalling NodeDesk leaves Sunshine and Tailscale installed. For one-time support, click <strong>Stop sharing</strong> or press <strong>Ctrl + Shift + F11</strong> to revoke control. <a href={repo + '/blob/main/docs/security.md'}>Read the security guide</a>.</>],
  ['Why is the Windows download a preview?', <>The installer is unsigned. Physical two-PC testing and an independent review of the encrypted session protocol are still pending. <a href={repo + '/issues'}>Report problems on GitHub</a> without including codes or personal information.</>],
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
    <footer className="wrap"><Brand/><p>Built with <a href="https://github.com/SunshineStream/Sunshine">Sunshine</a>, <a href="https://moonlight-stream.org/">Moonlight</a> and <a href="https://alphacephei.com/vosk/">Vosk</a>.</p>
      <a href={repo + '/blob/main/docs/security.md'}><LockKeyhole size={14}/>Security</a><a href={repo + '/blob/main/LICENSE'}>GPLv3</a><a href={repo}><Github size={16}/>GitHub</a>
    </footer>
  </div>
}
