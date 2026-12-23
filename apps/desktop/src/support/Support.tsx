import { useEffect, useRef, useState, type PointerEvent as Pointer, type KeyboardEvent as Keyboard } from 'react'
import { ArrowLeft, ArrowRight, Check, Copy, Globe2, Laptop, LockKeyhole, MonitorUp, X } from 'lucide-react'
import { type Role, newCode, normalizeCode } from './channel'
import { session } from './session'
import { position } from './video'
import { api } from '../lib/api'

const primary = 'rounded-xl bg-emerald-400 px-5 py-3 text-sm font-semibold text-zinc-950 hover:bg-emerald-300 disabled:opacity-40'
const secondary = 'rounded-xl border border-zinc-700 px-5 py-3 text-sm font-semibold text-zinc-100 hover:bg-zinc-800 disabled:opacity-40'
const input = 'w-full rounded-xl border border-zinc-700 bg-zinc-950 p-3 text-sm outline-none focus:border-emerald-400'
const panel = 'rounded-2xl border border-zinc-800 bg-zinc-900/50 p-6'
const native = '__TAURI_INTERNALS__' in window
const storeKey = 'nodedesk.support.address'
type Stage = 'start' | 'connecting' | 'waiting' | 'verify' | 'live'

export default function Support({ onExit }: {onExit: () => void}) {
  const current = useRef<ReturnType<typeof session> | null>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const [stage, setStage] = useState<Stage>('start')
  const [role, setRole] = useState<Role>('host')
  const [invite, setInvite] = useState('')
  const [code, setCode] = useState('')
  const [check, setCheck] = useState('')
  const [error, setError] = useState('')
  const [copied, setCopied] = useState(false)
  const [working, setWorking] = useState(false)
  const [control, setControl] = useState(false)
  const [address, setAddress] = useState(() => localStorage.getItem(storeKey) || '')
  const [matched, setMatched] = useState(false)
  const screen = role === 'join' && stage === 'live'
  const lastMove = useRef(0)
  const busy = stage !== 'start'
  useEffect(() => {
    // An update must not end a session. Closing this screen lifts the block.
    if (!busy) return
    void api.supportActive(true).catch(() => {})
    return () => { void api.supportActive(false).catch(() => {}) }
  }, [busy])
  useEffect(() => {
    const stop = () => current.current?.close()
    window.addEventListener('pagehide', stop)
    return () => { window.removeEventListener('pagehide', stop); stop() }
  }, [])
  useEffect(() => {
    if (!screen || !control) return
    const reset = () => current.current?.input({ kind: 'reset' })
    const wheel = (e: WheelEvent) => {
      e.preventDefault()
      if (e.deltaY) current.current?.input({kind:'wheel', delta:e.deltaY > 0 ? -120 : 120})
    }
    const el = canvas.current!
    el.focus()
    el.addEventListener('wheel', wheel, {passive:false})
    window.addEventListener('blur', reset)
    return () => { el.removeEventListener('wheel', wheel); window.removeEventListener('blur', reset) }
  }, [screen,control])
  function begin(as:Role) {
    if (current.current) return
    try {
      const value = as === 'host' ? newCode() : normalizeCode(invite)
      setError(''); setMatched(false); setCopied(false); setWorking(false); setControl(false)
      setRole(as); setCode(value); setInvite(''); setStage('connecting')
      current.current = session(as, value, address.trim(), canvas.current!, {
        waiting() { setStage('waiting') },
        approve(digits) { setCheck(digits); setStage('verify') },
        live(enabled) { setControl(enabled); setStage('live') },
        failed(message) {
          setStage('start'); setError(message); setWorking(false); setControl(false)
          setCheck(''); setCode(''); current.current = null
        },
      })
    } catch (e) { setStage('start'); setError(String(e)) }
  }
  async function share(enabled: boolean) {
    if (!matched || working) return
    setWorking(true); setError('')
    try { await current.current?.share(enabled) }
    catch (e) { setError(e instanceof DOMException ? 'Screen selection cancelled or blocked. Choose a screen to share.' : String(e)) }
    finally { setWorking(false) }
  }
  function pointer(e:Pointer<HTMLCanvasElement>, action:'move'|'up'|'down') {
    if (!control) return
    if (action === 'move') {
      const now = performance.now()
      if (now - lastMove.current < 15) return
      lastMove.current = now
    }
    const pos = position(e.currentTarget.getBoundingClientRect(), e.clientX, e.clientY)
    if (!pos) {
      if (action === 'up') current.current?.input({kind:'reset'})
      return
    }
    if (action === 'down') {
      e.currentTarget.focus()
      e.currentTarget.setPointerCapture(e.pointerId)
    }
    e.preventDefault()
    current.current?.input({kind:'pointer', ...pos, button:Math.max(0, e.button), action})
  }
  function keyboard(e:Keyboard<HTMLCanvasElement>, down:boolean) {
    if (!control) return
    if (e.key === 'Escape' && e.shiftKey) { e.currentTarget.blur(); return }
    e.preventDefault()
    if (e.keyCode > 0 && e.keyCode < 256 && ![91,92,93,122,123].includes(e.keyCode)) {
      current.current?.input({kind:'key', vk:e.keyCode, down})
    }
  }
  const addressPanel = <details className="mt-6 text-sm text-zinc-400" open={!!address || error.toLowerCase().includes('relay')}>
    <summary className="cursor-pointer">Relay settings</summary>
    <label className="mt-3 block">Custom relay address
      <input className={input + ' mt-2'} type="url" placeholder="https://relay.example.org" value={address} onChange={e=>{
        setAddress(e.target.value)
        localStorage.setItem(storeKey,e.target.value.trim())
      }} />
    </label>
    <p className="mt-2 text-xs">Both computers must use the same trusted address. Leave blank for the NodeDesk default.</p>
  </details>
  return <main className={screen ? 'flex h-screen flex-col bg-black' : 'mx-auto max-w-3xl px-6 py-7'}>
    <div className="flex items-center justify-between gap-4">
      {stage === 'start' ? <button className="flex items-center gap-2 text-sm text-zinc-400 hover:text-white" onClick={onExit}><ArrowLeft size={17}/>Back</button> :
        <div className="flex items-center gap-2 p-3 text-sm text-emerald-300"><LockKeyhole size={17}/>{stage === 'live' ? control ? 'Remote control active' : 'View only' : 'Internet support'}</div>}
      {stage !== 'start' && <button className="m-2 flex items-center gap-2 rounded-lg bg-red-600 px-4 py-2 text-sm font-semibold text-white hover:bg-red-500" onClick={() => current.current?.close()}>
        <X size={16}/>{stage === 'live' ? screen ? 'Disconnect' : 'Stop sharing' : role === 'host' && stage === 'verify' ? 'Decline' : 'Cancel'}
      </button>}
    </div>
    {stage === 'start' && <>
      <div className="mb-7 mt-8 flex items-center gap-3"><Globe2 className="text-emerald-400"/><h1 className="text-2xl font-semibold">Internet support</h1></div>
      <div className="grid gap-4 sm:grid-cols-2">
        <section className={panel+' flex flex-col'}>
          <MonitorUp className="text-emerald-400"/><h2 className="mt-4 text-lg font-semibold">I need help</h2>
          <p className="mb-6 mt-2 flex-1 text-sm leading-relaxed text-zinc-400">Create a private invitation. You choose what to share and when to stop.</p>
          <button className={primary} onClick={() => begin('host')}>Create one-time code</button>
        </section>
        <form className={panel+' flex flex-col'} onSubmit={e=>{e.preventDefault();begin('join')}}>
          <Laptop className="text-emerald-400"/><h2 className="mt-4 text-lg font-semibold">I’m helping</h2>
          <label className="mb-4 mt-2 flex-1 text-sm text-zinc-400">Enter the code they gave you
            <input className={input+' mt-3 font-mono uppercase'} placeholder="XXXX XXXX XXXX XXXX" autoCapitalize="characters" autoComplete="off" spellCheck={false} maxLength={24} value={invite} onChange={e=>setInvite(e.target.value)}/>
          </label>
          <button className={secondary+' flex items-center justify-center gap-2'} type="submit" disabled={!invite.trim()}>Connect <ArrowRight size={16}/></button>
        </form>
      </div>
      <p className="mt-5 text-sm leading-relaxed text-zinc-400">Only share with someone you know and trust. This session does not save pairing or grant future access.</p>
      {addressPanel}
    </>}
    {stage === 'connecting' && <p className="mt-16 text-center text-zinc-300">Connecting to the relay…</p>}
    {stage === 'waiting' && <section className={panel+' mt-10 text-center'}>
      <h1 className="text-xl font-semibold">Share this code privately</h1>
      <p className="mt-3 text-sm text-zinc-400">Valid for five minutes, for one helper. Your screen is still private.</p>
      <p className="my-7 select-text font-mono text-3xl font-semibold tracking-wider text-emerald-300">{code.match(/.{4}/g)?.join(' ')}</p>
      <button className={secondary+' mx-auto flex items-center gap-2'} onClick={async()=>{
        try { await navigator.clipboard.writeText(code); setCopied(true) }
        catch { setError('Select the code above and copy it manually.') }
      }}>{copied ? <Check size={16}/> : <Copy size={16}/>}{copied ? 'Copied' : 'Copy code'}</button>
    </section>}
    {stage === 'verify' && <section className={panel+' mt-6'}>
      <h1 className="text-xl font-semibold">Check the same number appears on both PCs</h1>
      <p className="my-5 font-mono text-4xl tracking-widest text-emerald-300">{check}</p>
      {role === 'host' ? <>
        <label className="flex items-start gap-3 text-sm"><input className="mt-1 accent-emerald-400" type="checkbox" checked={matched} onChange={e => setMatched(e.target.checked)}/>I confirmed this number with the person I trust over a call.</label>
        <p className="my-5 text-sm leading-relaxed text-zinc-400">View only shares a screen or window. Control allows this person to use your mouse and keyboard, open apps and change files. It requires one monitor and Entire screen.</p>
        <div className="flex flex-wrap gap-3">
          <button className={primary} disabled={!matched || working} onClick={()=>void share(false)}>Share view only</button>
          {native && <button className={secondary} disabled={!matched || working} onClick={()=>void share(true)}>Allow remote control</button>}
        </div>
      </> : <p className="text-sm text-zinc-300">Read this number to the other person. Waiting for them to approve and select a screen…</p>}
    </section>}
    {stage === 'live' && role === 'host' && <section className={panel+' mt-7'}>
      <h1 className="text-xl font-semibold">You’re sharing your screen</h1>
      <p className="my-4 text-zinc-300">{control ? 'The helper can use your mouse and keyboard. Press Ctrl+Shift+F11 to end remote control immediately.' : 'Your helper can see the shared content. Only you can control this PC.'}</p>
      {control && <button className={secondary} onClick={()=>current.current?.stopControl()}>Switch to view only</button>}
    </section>}
    <div className={screen ? 'flex min-h-0 flex-1 items-center justify-center overflow-hidden' : 'hidden'}>
      <canvas aria-label="Remote screen" className="h-auto max-h-full w-auto max-w-full touch-none outline-none focus:ring-1 focus:ring-emerald-600" tabIndex={control ? 0 : -1} ref={canvas}
        onPointerMove={e=>pointer(e,'move')} onPointerDown={e=>pointer(e,'down')} onPointerUp={e=>pointer(e,'up')}
        onContextMenu={e=>e.preventDefault()} onPointerCancel={()=>current.current?.input({kind:'reset'})}
        onBlur={()=>current.current?.input({kind:'reset'})}
        onKeyDown={e=>keyboard(e,true)} onKeyUp={e=>keyboard(e,false)}/>
    </div>
    {screen && control && <p className="p-2 text-center text-xs text-zinc-400">Click inside the screen to type. Shift + Esc returns focus to NodeDesk.</p>}
    {error && <p role="status" className="mt-4 rounded-xl border border-zinc-700 bg-zinc-900 p-4 text-sm text-zinc-200">{error}</p>}
  </main>
}
