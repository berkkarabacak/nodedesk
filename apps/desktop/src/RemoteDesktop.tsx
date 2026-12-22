import { useEffect, useRef, useState, type FormEvent } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ArrowUpRight, ChevronDown, Clipboard, Mic, Monitor } from 'lucide-react'
import type { Account } from './Personal'

type Props = {
  account?: Account
  disabled: boolean
  onBusyChange: (busy: boolean) => void
}

const savedPcKey = 'nodedesk.rdp.lastDirectPC'
const field = 'w-full min-w-0 rounded-xl border border-zinc-700 bg-zinc-950 px-3 py-2.5 text-sm focus:border-emerald-300 focus:outline-none disabled:opacity-50'
const check = 'inline-flex cursor-pointer items-center gap-2 text-sm text-zinc-200'

function lastComputer() {
  try { return localStorage.getItem(savedPcKey) ?? '' } catch { return '' }
}

export default function RemoteDesktop({ account, disabled, onBusyChange }: Props) {
  const [expanded, setExpanded] = useState<boolean>()
  const [address, setAddress] = useState(lastComputer)
  const [remember, setRemember] = useState(!!address)
  const [selected, setSelected] = useState('')
  const [microphone, setMicrophone] = useState(false)
  const [clipboard, setClipboard] = useState(false)
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [message, setMessage] = useState('')
  const working = useRef(false)
  const signedIn = account?.state === 'Running'
  const peers = signedIn ? account.devices.filter(d => d.online) : []
  const peer = peers.find(d => d.id === selected)
  const open = expanded ?? !signedIn
  const locked = disabled || pending
  const ready = selected ? !!peer : !!address.trim()

  function resetChoices() {
    setMicrophone(false)
    setClipboard(false)
    setError('')
    setMessage('')
  }

  // Account refresh must never redirect an existing choice to a different PC.
  useEffect(() => {
    setSelected('')
    resetChoices()
  }, [account?.localId])
  useEffect(() => {
    if (disabled) resetChoices()
  }, [disabled])
  useEffect(() => {
    if (selected && !peer) {
      setSelected('')
      resetChoices()
      setError('That computer is offline. Select an available PC to continue.')
    }
  }, [selected, peer])

  function rememberPC(value: string) {
    try {
      if (value) localStorage.setItem(savedPcKey, value)
      else localStorage.removeItem(savedPcKey)
    } catch {
      setError('Could not update the saved PC in local storage.')
    }
  }

  async function connect(event: FormEvent) {
    event.preventDefault()
    if (!ready || locked || working.current) return
    const target = peer
      ? { kind: 'personal', value: peer.id }
      : { kind: 'direct', value: address.trim() }
    working.current = true
    setPending(true)
    onBusyChange(true)
    resetChoices()
    try {
      await invoke('rdp_connect', { target, microphone, clipboard })
      if (target.kind === 'direct' && remember) rememberPC(target.value)
      setMessage('Remote Desktop opened. Check the computer and approve your sharing choices in Windows.')
    } catch (e) {
      setError(String(e))
    } finally {
      working.current = false
      setPending(false)
      onBusyChange(false)
    }
  }

  return <section aria-label="RDP connection" className="mb-5 rounded-2xl border border-zinc-800 bg-zinc-900/70">
    <button className="flex w-full items-center gap-3 p-4 text-left" aria-expanded={open}
      aria-controls="rdp-options" aria-label="Windows Remote Desktop"
      onClick={() => { setExpanded(!open); resetChoices() }}>
      <span className="rounded-xl bg-emerald-300/10 p-2 text-emerald-300"><Monitor size={21}/></span>
      <span className="mr-auto">
        <span className="block font-semibold">Windows Remote Desktop</span>
        <span className="block text-sm text-zinc-400">Built-in microphone and clipboard sharing · No extra installs</span>
      </span>
      <ChevronDown size={18} className={'shrink-0 text-zinc-400 ' + (open ? 'rotate-180' : '')}/>
    </button>
    <form id="rdp-options" hidden={!open} className="px-5 pb-5" onSubmit={connect}>
      <fieldset disabled={locked} className="min-w-0 space-y-3">
        <div className="flex items-center gap-2">
          {peers.length > 0 && <select aria-label="Remote Desktop computer" value={selected}
            className={field + (selected ? '' : ' max-w-44')}
            onChange={e => { setSelected(e.target.value); resetChoices() }}>
            <option value="">Enter an address</option>
            {peers.map(d => <option value={d.id} key={d.id}>{d.name} · {d.address}</option>)}
          </select>}
          {!selected && <input aria-label="PC name or private IP" autoComplete="off" spellCheck={false}
            className={field} placeholder="PC name or private IP" value={address} maxLength={63}
            onChange={e => { setAddress(e.target.value); resetChoices() }}/>}
          <button type="submit" disabled={!ready || locked}
            className="inline-flex shrink-0 items-center gap-1.5 rounded-xl bg-emerald-300 px-4 py-2.5 text-sm font-semibold text-zinc-950 hover:bg-emerald-200 disabled:cursor-not-allowed disabled:opacity-40">
            {pending ? 'Opening…' : 'Open Remote Desktop'}<ArrowUpRight size={16}/>
          </button>
        </div>
        <div className="flex flex-wrap gap-x-5 gap-y-2">
          <label className={check}>
            <input type="checkbox" className="accent-emerald-300" checked={microphone} onChange={e => setMicrophone(e.target.checked)}/>
            <Mic size={15}/>Use my microphone
          </label>
          <label className={check}>
            <input type="checkbox" className="accent-emerald-300" checked={clipboard} onChange={e => setClipboard(e.target.checked)}/>
            <Clipboard size={15}/>Share clipboard
          </label>
          {!selected && <label className={check + ' ml-auto'}>
            <input type="checkbox" className="accent-emerald-300" checked={remember} onChange={e => {
              setRemember(e.target.checked)
              if (!e.target.checked) rememberPC('')
            }}/>
            Remember this PC
          </label>}
        </div>
        {clipboard && <p className="text-sm text-amber-200">Windows can share existing clipboard contents and files in both directions. Clear sensitive items first.</p>}
        <p className="text-sm leading-relaxed text-zinc-400">
          Connect over your LAN or private network. The other PC only needs Remote Desktop enabled on Windows Pro, Enterprise, Education or Server. Windows handles sign-in and sharing prompts and may lock the remote screen.{' '}
          <button type="button" className="text-emerald-300 hover:underline" onClick={() => {
            setError('')
            void invoke('rdp_settings').catch(e => setError(String(e)))
          }}>Remote Desktop settings on this PC ↗</button>
        </p>
      </fieldset>
      {disabled && <p className="mt-2 text-sm text-zinc-400">Finish the current task or disconnect the active session first.</p>}
      {error && <p role="alert" className="mt-2 text-sm text-amber-200">{error}</p>}
      {message && <p role="status" className="mt-2 text-sm text-emerald-200">{message}</p>}
    </form>
  </section>
}
