import { useEffect, useRef, useState } from 'react'
import {
  ArrowDown, ArrowDownToLine, ChevronLeft, ChevronRight, Images, ArrowUpRight, Check, ChevronDown, CircleHelp,
  Copy, Fingerprint, Github, HeartHandshake, Laptop, Link2, LockKeyhole,
  Menu, Monitor, Network, PackageOpen, ShieldCheck, X,
} from 'lucide-react'
import Devices from '../sections/Devices'

const repo = 'https://github.com/berkkarabacak/nodedesk'
const release = repo + '/releases/download/v1.4.0-preview.1/'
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
      <Images size={17}/>See app screens
    </button>
    <dialog ref={dialog} aria-labelledby="screen-title" className="tour">
      <div className="tour-head">
        <span className="kicker">App tour · {page + 1} / {screens.length}</span>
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
      <div className="kicker"><span className="dot"/> Free &amp; open source</div>
      <h1 id="headline">Remote desktop,<br/><em>made simple.</em></h1>
      <p>Help a friend or reach your own PC with NodeDesk, a free TeamViewer alternative for computers on the same local or private network.</p>
      <div className="actions"><Download/><Share/></div>
      <div className="meta">{platform} <span>·</span> Unsigned preview <span>·</span> <a href="#downloads">Other platforms <ArrowDown size={13}/></a></div>
    </div>
    <Devices />
  </section>
}

const features = [
  [PackageOpen, 'One Windows installer', 'Use the same file on both PCs.'],
  [Fingerprint, 'No NodeDesk account', 'Pair directly with a four-digit PIN.'],
  [Network, 'Direct connections', 'Use your LAN or a private VPN.'],
  [Github, 'Free under GPLv3', 'Read, modify and share the code.'],
] as const

function NetworkHelp() {
  return <details className="network">
    <summary><CircleHelp size={17}/> On different networks? <ChevronDown size={17}/></summary>
    <p>NodeDesk has no public relay. Both PCs need a private route to each other before pairing. If you already have a VPN that connects them, use it. Otherwise, you can <a href="https://tailscale.com/docs/features/sharing">share the host PC via Tailscale</a>, then choose <strong>Scan network</strong> in NodeDesk. Tailscale requires separate setup. Remove the share when you finish.</p>
  </details>
}

function Guide() {
  const [host, setHost] = useState(() => new URLSearchParams(location.search).get('help') === '1')
  useEffect(() => {
    if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView({ behavior: 'instant' })
  }, [])
  const steps = host ? [
    ['Install on this PC', <>Run <a href={setup}>NodeDesk-Setup-x64.exe</a>. Choose <strong>Allow this computer to be controlled</strong> and click <strong>Continue</strong>. Windows may ask permission to install the included Sunshine host.</>],
    ['Check who’s connecting', <>Ask the person helping you to read their four-digit PIN over a call. Only accept a request you expected from someone you trust.</>],
    ['Approve on your PC', <>Enter their PIN under <strong>Approve a pairing</strong> and click <strong>Approve</strong>. Keep the separate Settings access code private. Pairing lasts beyond this session.</>],
  ] as const : [
    ['Install on both PCs', <>Run the <a href={setup}>same Windows installer</a> on both computers. Choose <strong>Control my computers</strong> on yours. Your friend chooses <strong>Allow this computer to be controlled</strong>.</>],
    ['Find your friend’s PC', <>Open <strong>My Computers</strong> and choose <strong>Scan network</strong>. Select <strong>Pair</strong> next to the correct PC and read the four-digit PIN to your friend.</>],
    ['Connect after approval', <>Your friend enters the PIN under <strong>Approve a pairing</strong> and clicks <strong>Approve</strong>. Close the Moonlight confirmation, choose <strong>Done</strong> and click <strong>Connect</strong>.</>],
  ] as const
  return <section className="wrap section guide" id="setup" aria-labelledby="guide-title">
    <div>
      <div className="kicker">Setup guide</div>
      <h2 id="guide-title">Your first connection</h2>
      <p>Start with both PCs on the same trusted Wi-Fi or private network.</p>
      <div className="switch" role="group" aria-label="Which computer are you using?">
        <button aria-pressed={!host} onClick={() => setHost(false)}><Laptop size={18}/>I’m helping</button>
        <button aria-pressed={host} onClick={() => setHost(true)}><Monitor size={18}/>I need help</button>
      </div>
      <NetworkHelp/>
      <div className="guide-actions">{host ? <Download/> : <Share/>}<Tour/></div>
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
        <p>One Windows setup file includes the desktop app, Sunshine, Moonlight and WebView2. No separate component downloads.</p>
        <a className="source" href={repo + '/releases'}>All releases on GitHub <ArrowUpRight size={16}/></a>
      </div>
      <div className="formats">
        <div className="win">
          <div><h3>Windows <span>Preview</span></h3><p>{platform} · 369 MB · Unsigned EXE</p></div>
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
        <p className="other">macOS and Linux controllers need <a href="https://moonlight-stream.org/">Moonlight</a>. Linux hosting requires Sunshine.</p>
      </div>
    </div>
  </section>
}

const questions = [
  ['Is NodeDesk really free?', <>Yes. NodeDesk is free and open source under the <a href={repo + '/blob/main/LICENSE'}>GNU GPLv3</a>. There is no NodeDesk subscription, account or session timer. Third-party networking services have their own terms.</>],
  ['Can I help someone in another city?', <>Yes, if the two computers can reach each other over a private network. Unlike TeamViewer, NodeDesk has no built-in public relay. Set up a shared VPN such as <a href="https://tailscale.com/docs/features/sharing">Tailscale</a> before you pair. The four-digit PIN approves pairing only.</>],
  ['What if my friend’s PC doesn’t appear?', <>Keep NodeDesk open on both computers. Check that the other PC has finished host setup and is awake. Use a trusted network that allows devices to reach each other, then try <strong>Scan network</strong> again. If Sunshine already has its own login, approve the PIN in its web interface.</>],
  ['What access am I granting?', <>Pairing allows remote keyboard, mouse and screen access. Only pair with someone you trust. Keep the separate Settings access code private. It enables additional privileges such as files, terminal commands and power controls. NodeDesk signs these requests but does not encrypt their contents. Use an encrypted VPN on untrusted networks. <a href={repo + '/blob/main/docs/security.md'}>Read the security model</a>.</>],
  ['How do I stop access?', <>Use <strong>Disconnect</strong> to end the current stream. The pairing remains trusted. Remove the paired client in Sunshine and revoke any VPN share to prevent future connections. If you shared the Settings access code, regenerate it too. Windows lists Sunshine separately under Installed apps, so removing NodeDesk alone leaves the host service installed.</>],
  ['Why is the Windows download a preview?', <>This installer is unsigned and still needs testing across real hardware and networks. Try it on two PCs you control before relying on it for support. Please <a href={repo + '/issues'}>report problems on GitHub</a> without including access codes or personal information.</>],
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
    <footer className="wrap"><Brand/><p>Built with <a href="https://github.com/SunshineStream/Sunshine">Sunshine</a> and <a href="https://moonlight-stream.org/">Moonlight</a>.</p>
      <a href={repo + '/blob/main/docs/security.md'}><LockKeyhole size={14}/>Security</a><a href={repo + '/blob/main/LICENSE'}>GPLv3</a><a href={repo}><Github size={16}/>GitHub</a>
    </footer>
  </div>
}
