import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ArrowUpRight, Clipboard, Mic, ShieldCheck } from 'lucide-react'
import type { Account } from './Personal'

type Status = {
  phase: 'idle' | 'waiting' | 'connecting' | 'review' | 'active' | 'error'
  controller: boolean
  peer: string
  code: string
  session: string
  clipboard: boolean
  microphone: boolean
  cable: boolean
  message: string
}
type Props = {
  account?: Account
  localName: string
  disabled: boolean
  onActivity: (active: boolean) => void
}
type Run = (command: 'sharing_offer' | 'sharing_join' | 'sharing_approve' | 'sharing_stop', args?: Record<string, unknown>) => void

const primary = 'shrink-0 rounded-xl bg-emerald-300 px-4 py-2 text-sm font-semibold text-zinc-950 hover:bg-emerald-200 disabled:cursor-not-allowed disabled:opacity-40'
const stop = 'shrink-0 rounded-xl border border-rose-300/40 px-4 py-2 text-sm font-semibold text-rose-200 hover:bg-rose-900/50 disabled:opacity-50'
const hint = 'text-sm leading-relaxed text-zinc-400'
const privacy = 'Newly copied plain text goes both ways, including any secrets you copy. Files and images stay local.'

function CableHelp() {
  const [failed, setFailed] = useState(false)
  return <p className={hint}>
    To receive a microphone, install the optional VB-CABLE driver on this PC and restart Windows. Choose <strong>CABLE Output</strong> in your call app.{' '}
    <button className="inline-flex items-center gap-1 text-emerald-300 hover:underline" onClick={() => void invoke('open_cable').catch(() => setFailed(true))}>
      Get VB-CABLE <ArrowUpRight size={14} />
    </button>
    {failed && <span className="select-text"> Open https://vb-audio.com/Cable/ in your browser.</span>}
  </p>
}

function Options({ account, disabled, cable, run }: {
  account: Account; disabled: boolean; cable: boolean; run: Run
}) {
  const [clipboard, setClipboard] = useState(false)
  const [microphone, setMicrophone] = useState(false)
  const [selected, setSelected] = useState('')
  const devices = account.devices.filter(d => d.online)
  const target = devices.find(d => d.address === account.active && d.paired)
  const controller = devices.find(d => d.id === selected)
  return <div className="rounded-2xl border border-zinc-800 bg-zinc-900/70 p-4">
    <div className="mb-3 flex items-center gap-2 text-sm font-semibold">
      <ShieldCheck className="shrink-0 text-emerald-300" size={18} />
      {target ? <h2 className="truncate">Share with {target.name} for this session</h2> : <h2>Clipboard and microphone requests</h2>}
    </div>
    {target ? <>
      <div className="flex flex-wrap items-center gap-3">
        <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-zinc-700 px-3 py-2 text-sm has-[:checked]:border-emerald-400 has-[:checked]:text-emerald-200">
          <input type="checkbox" className="accent-emerald-300" checked={clipboard} disabled={disabled} onChange={e => setClipboard(e.target.checked)} />
          <Clipboard size={16}/>Sync text both ways
        </label>
        <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-zinc-700 px-3 py-2 text-sm has-[:checked]:border-emerald-400 has-[:checked]:text-emerald-200">
          <input type="checkbox" className="accent-emerald-300" checked={microphone} disabled={disabled} onChange={e => setMicrophone(e.target.checked)} />
          <Mic size={16}/>Send my microphone
        </label>
        <button className={primary + ' ml-auto'} disabled={disabled || !(clipboard || microphone)}
          onClick={() => run('sharing_offer', { id: target.id, clipboard, microphone })}>Start sharing</button>
      </div>
      <p className={hint + ' mt-3'}>Approve on the other PC before sharing starts. {clipboard && privacy} {microphone && 'Your default microphone goes to the remote PC only. That PC needs VB-CABLE.'}</p>
    </> : <>
      <div className="flex items-center gap-3">
        <select aria-label="Requesting computer" className="min-w-0 flex-1 rounded-xl border border-zinc-700 bg-zinc-950 px-3 py-2 text-sm" disabled={disabled} value={controller?.id ?? ''} onChange={e => setSelected(e.target.value)}>
          <option value="">Choose the PC that requested sharing</option>
          {devices.map(d => <option value={d.id} key={d.id}>{d.name} · {d.address}</option>)}
        </select>
        <button disabled={disabled || !controller} className={primary} onClick={() => controller && run('sharing_join', { id: controller.id })}>Review request</button>
      </div>
      <details className="mt-2 text-sm text-zinc-400">
        <summary className="cursor-pointer">How to receive a microphone</summary>
        {cable ? <p className={hint}>Select CABLE Output as the microphone in your call app.</p> : <CableHelp/>}
      </details>
    </>}
  </div>
}

// Keep this component mounted even when the Tailscale account refresh fails.
// The session state and Stop button are independent of device discovery.
export default function Sharing({ account, localName, disabled, onActivity }: Props) {
  const [status, setStatus] = useState<Status>()
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [unreachable, setUnreachable] = useState(false)
  const [confirmed, setConfirmed] = useState('')
  const epoch = useRef(0)
  const working = useRef(false)
  const engaged = useRef(false)

  const refresh = useCallback(async () => {
    const ticket = ++epoch.current
    try {
      const current = await invoke<Status>('sharing_status')
      if (ticket !== epoch.current) return
      engaged.current = current.phase !== 'idle' && current.phase !== 'error'
      setStatus(current)
      setUnreachable(false)
      if (current.phase !== 'review') setConfirmed('')
    } catch {
      if (ticket === epoch.current) {
        setUnreachable(true)
        setConfirmed('')
      }
    }
  }, [])

  const live = !!status && status.phase !== 'idle' && status.phase !== 'error'
  const locked = pending || live || (unreachable && engaged.current)
  useEffect(() => { onActivity(locked) }, [locked, onActivity])
  useEffect(() => {
    void refresh()
    return () => {
      ++epoch.current
      if (engaged.current) void invoke('sharing_stop').catch(() => {})
    }
  }, [refresh])
  useEffect(() => {
    const poll = () => { if (!working.current) void refresh() }
    const timer = window.setInterval(poll, locked || unreachable ? 1000 : 9000)
    window.addEventListener('focus', poll)
    return () => { window.clearInterval(timer); window.removeEventListener('focus', poll) }
  }, [locked, unreachable, refresh])

  const run: Run = async (command, args) => {
    if (working.current) return
    const ticket = ++epoch.current
    working.current = true
    engaged.current = true
    setPending(true)
    setError('')
    setConfirmed('')
    try {
      if (args) await invoke(command, args)
      else await invoke(command)
    } catch (e) {
      if (ticket === epoch.current) setError(String(e))
    } finally {
      if (ticket === epoch.current) {
        await refresh()
        working.current = false
        setPending(false)
      }
    }
  }

  const online = account?.devices.filter(d => d.online) ?? []
  const target = online.find(d => d.paired && d.address === account?.active)
  const canJoin = !!account?.hosting && account.running && !account.active && online.length > 0
  const options = account?.state === 'Running' && (target || canJoin)
  if (!live && !options && !locked && !error && !unreachable && status?.phase !== 'error') return null

  const active = status?.phase === 'active'
  const review = status?.phase === 'review' && !status.controller
  const hasCode = !!status && /^\d{6}$/.test(status.code)
  const blockedMic = review && status.microphone && !status.cable
  const reviewKey = review && hasCode && status.session && !blockedMic
    ? JSON.stringify([status.session, status.code, status.clipboard, status.microphone]) : ''
  return <section aria-label="Session sharing" className={locked ? 'sticky top-2 z-20 mb-4' : 'mb-4'}>
    {unreachable && <div role="alert" className="mb-2 flex items-center justify-between gap-3 rounded-xl bg-amber-950 p-3 text-sm text-amber-100">
      Sharing status unavailable. Stop sharing to be safe.
      <button className={stop} disabled={pending} onClick={() => run('sharing_stop')}>Stop sharing</button>
    </div>}
    {(error || status?.phase === 'error') && <p role="alert" className="mb-2 rounded-xl bg-amber-950 p-3 text-sm text-amber-100">
      {error || status?.message || 'Sharing stopped. Try again on both PCs.'}
    </p>}
    {live && status ? <div className="space-y-2 rounded-2xl border border-emerald-700 bg-zinc-900 p-4 shadow-xl">
      <div className="flex items-center gap-3">
        <div role="status" className="mr-auto min-w-0">
          <h2 className="truncate font-semibold">
            {active ? 'Sharing with' : review ? 'Request from' : 'Waiting for'} {status.peer}
          </h2>
          <div className="mt-1 flex flex-wrap gap-x-4 gap-y-1 text-sm text-emerald-200">
            {status.clipboard && <span className="inline-flex items-center gap-1"><Clipboard size={15}/>Two-way text</span>}
            {status.microphone && <span className="inline-flex items-center gap-1"><Mic size={15}/>{status.controller ? 'Send microphone' : 'Receive microphone'}</span>}
          </div>
        </div>
        {!active && hasCode && <strong className="font-mono text-2xl tracking-widest text-emerald-200">{status.code}</strong>}
        {!unreachable && <button className={stop} disabled={pending} onClick={() => run('sharing_stop')}>{active ? 'Stop sharing' : 'Cancel'}</button>}
      </div>
      {active ? <p className={hint}>Sharing stops on disconnect or after four hours. {status.microphone && !status.controller && 'Select CABLE Output in your call app.'}</p>
        : review ? <>
          {status.clipboard && <p className={hint}>{privacy}</p>}
          {blockedMic ? <>
            <p className="text-sm text-amber-200">Cancel and retry after setup, or request text only on the other PC.</p>
            <CableHelp/>
          </> : status.microphone && <p className={hint}>Select CABLE Output in your call app to use the other PC’s microphone.</p>}
          <div className="flex items-center justify-between gap-3">
            <label className="flex items-center gap-2 text-sm">
              <input type="checkbox" className="accent-emerald-300" checked={!!reviewKey && confirmed === reviewKey}
                disabled={!reviewKey || pending || unreachable} onChange={e => setConfirmed(e.target.checked ? reviewKey : '')}/>
              The six digits match on both PCs
            </label>
            <button className={primary} disabled={pending || unreachable || !reviewKey || confirmed !== reviewKey || !canJoin || account?.state !== 'Running' || !(status.clipboard || status.microphone)}
              onClick={() => run('sharing_approve', { session: status.session })}>Allow</button>
          </div>
        </> : <p className={hint}>
          {status.controller ? <>On the remote PC, open NodeDesk, select <strong>{localName}</strong> and click <strong>Review request</strong>. Compare the six digits and allow only if they match.</> : 'Waiting for the other PC to respond.'} Setup expires in two minutes.
        </p>}
    </div> : options && account && status && !unreachable && <Options key={account.localId + '/' + (target?.id ?? '')} account={account} cable={status.cable} disabled={disabled || pending} run={run}/>}
  </section>
}
