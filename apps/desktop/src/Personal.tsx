import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ArrowUpRight, ChevronRight, CircleHelp, Laptop, LoaderCircle, Monitor, MonitorSmartphone, RefreshCw, ShieldCheck } from 'lucide-react'
import { api, onEvent, type HeadlessStatus } from './lib/api'
import Sharing from './Sharing'
import RemoteDesktop from './RemoteDesktop'
import Voice from './Voice'

type Device = { id: string; name: string; address: string; online: boolean; paired: boolean }
export type Account = {
  state: string; email: string; localId: string; devices: Device[]; managedHost: boolean
  hosting: boolean; running: boolean; keepAwake: boolean; active?: string | null
}
type Props = { onSupport: () => void; onAdvanced: () => void }

const primary = 'inline-flex shrink-0 items-center justify-center gap-2 rounded-xl bg-emerald-300 px-5 py-3 text-sm font-semibold text-zinc-950 hover:bg-emerald-200 disabled:cursor-not-allowed disabled:opacity-45'
const secondary = 'inline-flex shrink-0 items-center justify-center gap-2 rounded-xl border border-zinc-700 bg-zinc-900 px-4 py-2 text-sm font-medium text-zinc-100 hover:bg-zinc-800 disabled:opacity-50'
const link = 'text-sm font-medium text-emerald-300 hover:underline disabled:opacity-50'
const panel = 'rounded-2xl border border-zinc-800 bg-zinc-900/70'
const hint = 'text-sm leading-relaxed text-zinc-400'

export default function Personal({ onSupport, onAdvanced }: Props) {
  const [account, setAccount] = useState<Account>()
  const [hostName, setHostName] = useState('This PC')
  const [display, setDisplay] = useState<HeadlessStatus>()
  const [busy, setBusy] = useState('')
  const [note, setNote] = useState('')
  const [error, setError] = useState('')
  const [networkError, setNetworkError] = useState('')
  const [confirm, setConfirm] = useState<'enable' | 'revoke' | null>(null)
  const [pin, setPin] = useState('')
  const [incoming, setIncoming] = useState('')
  const [sharing, setSharing] = useState(false)
  const [openingRdp, setOpeningRdp] = useState(false)
  const sequence = useRef(0)
  const refresh = useCallback(async () => {
    const ticket = ++sequence.current
    try {
      const status = await invoke<Account>('personal_status')
      if (ticket !== sequence.current) return
      setAccount(status)
      setNetworkError('')
      if (status.hosting) setDisplay(await api.headlessStatus())
    } catch (e) {
      if (ticket === sequence.current) { setAccount(undefined); setNetworkError(String(e)) }
    }
  }, [])
  useEffect(() => {
    void api.getAppInfo().then(info => setHostName(info.hostName)).catch(() => {})
    void refresh()
    const timer = window.setInterval(refresh, 9000)
    window.addEventListener('focus', refresh)
    return () => {
      ++sequence.current
      window.clearInterval(timer)
      window.removeEventListener('focus', refresh)
    }
  }, [refresh])
  useEffect(() => { setConfirm(null); setIncoming(''); setNote('') }, [account?.localId])

  const run = async (message: string, task: () => Promise<unknown>, success = '') => {
    if (busy) return
    setBusy(message); setNote(''); setError(''); setConfirm(null)
    try {
      await task()
      setNote(success)
    } catch (e) { setError(String(e)) }
    finally { setPin(''); setBusy(''); await refresh() }
  }
  const signedIn = account?.state === 'Running'
  const missing = account?.state === 'Missing'
  const disabled = !!busy || sharing || openingRdp
  const pair = (d: Device) => run('Pairing with ' + d.name, async () => {
    const unlisten = await onEvent('pair-pin', (value: string) => setPin(value))
    try { await invoke('personal_pair', { id: d.id }) } finally { unlisten() }
  }, 'Pairing verified. Choose Connect to open the desktop.')
  const openPage = (terms: boolean) => void invoke('account_page', { terms }).catch(e => setError(String(e)))
  const unavailable = account?.state === 'NotPersonal' || account?.state === 'NeedsMachineAuth'

  return <main className="mx-auto min-h-screen max-w-4xl px-8 pb-8">
    <header className="mb-7 flex items-center gap-4 border-b border-zinc-800 py-5">
      <MonitorSmartphone className="h-7 w-7 text-emerald-300" />
      <span className="mr-auto text-lg font-semibold tracking-tight">NodeDesk</span>
      <button disabled={disabled} className={secondary} onClick={onSupport}><CircleHelp size={16} />Internet support</button>
      <button disabled={disabled} className="text-sm text-zinc-400 hover:text-white" onClick={onAdvanced}>Advanced LAN</button>
    </header>
    <Sharing account={account} localName={hostName} disabled={!!busy || openingRdp} onActivity={setSharing}/>
    <Voice/>
    <RemoteDesktop account={account} disabled={!!busy || sharing || !!account?.active} onBusyChange={setOpeningRdp}/>
    {(networkError || error) && <div role="alert" className="mb-4 rounded-xl border border-amber-800/60 bg-amber-950/40 p-4 text-sm text-amber-200">
      {networkError || error} <button className="ml-2 underline" onClick={() => { setError(''); void refresh() }}>Refresh</button>
    </div>}
    {busy && <div role="status" className="sticky top-2 z-10 mb-5 rounded-xl border border-emerald-800 bg-emerald-950 p-4 text-emerald-100 shadow-lg">
      <div className="flex items-center gap-3 text-sm"><LoaderCircle className="animate-spin" size={18} />{busy}</div>
      {pin && <div className="mt-3 flex items-center gap-6"><b className="select-text text-3xl tracking-widest">{pin}</b>
        <span className="text-sm">Enter this PIN on the other PC under <b>Approve pairing</b>. Close the Moonlight result window to finish.</span></div>}
    </div>}
    {note && !busy && <p role="status" className="mb-5 text-sm text-emerald-300">{note}</p>}
    {!account && !networkError && <p className={hint}>Checking this PC…</p>}
    {account && !signedIn && <section className={panel + ' relative overflow-hidden p-9'}>
      <div aria-hidden="true" className="absolute -right-14 -top-12 h-72 w-72 rounded-full border border-emerald-300/10 bg-emerald-300/[0.03] p-9">
        <div className="grid h-full place-items-center rounded-full border border-emerald-300/20 bg-emerald-300/5"><Laptop size={80} strokeWidth={1.2} className="text-emerald-300"/></div>
      </div>
      <p className="mb-4 text-xs font-bold uppercase tracking-widest text-emerald-300">My computers · Optional account setup</p>
      <h1 className="max-w-md text-4xl font-semibold tracking-tight">Your desktop, wherever you are.</h1>
      <p className="mb-7 mt-4 max-w-md text-base leading-relaxed text-zinc-300">Sign in on both Windows PCs with the same Tailscale account. Approve each PC once, then connect from your list.</p>
      {unavailable ? <p className="text-sm text-amber-200">Select an approved personal device in Tailscale. Shared and tagged computers are excluded.</p> :
        <button disabled={disabled} className={primary} onClick={() => void run('Finish sign-in in your browser. Approve Windows setup if asked.', () => invoke('personal_login', { allowInstall: missing }))}>
          {missing ? 'Install Tailscale & sign in' : account.state === 'Stopped' ? 'Reconnect Tailscale' : 'Sign in with Tailscale'}<ArrowUpRight size={17}/>
        </button>}
      <div className="mt-7 flex max-w-xl items-start gap-3 border-t border-zinc-800 pt-5">
        <ShieldCheck className="mt-1 shrink-0 text-emerald-300" size={20} />
        <p className={hint}>{missing && 'NodeDesk downloads and installs the official Tailscale component with your approval. '}Tailscale provides your account and private network. Signing in alone does not grant desktop control. <button className={link} onClick={() => openPage(true)}>Tailscale terms</button></p>
      </div>
    </section>}
    {account && signedIn && <>
      <div className="mb-5 flex items-center gap-4">
        <div className="mr-auto min-w-0">
          <h1 className="text-2xl font-semibold tracking-tight">My computers</h1>
          <button onClick={() => openPage(false)} title="Manage devices in Tailscale" className="mt-1 flex max-w-full items-center gap-1 text-sm text-zinc-400 hover:text-emerald-300"><span className="truncate">{account.email}</span><ArrowUpRight size={14}/></button>
        </div>
        <button className={secondary} onClick={() => void refresh()}><RefreshCw size={15}/>Refresh</button>
      </div>
      {account.active && <div className="mb-4 flex items-center justify-between rounded-xl bg-emerald-950 p-4">
        <span className="text-sm text-emerald-200">Moonlight open · {account.devices.find(d => d.address === account.active)?.name ?? account.active}</span>
        <button className={secondary} disabled={!!busy} onClick={() => void run('Closing Moonlight…', () => api.disconnect(account.active ?? undefined))}>Disconnect</button>
      </div>}
      <section aria-label="Remote PCs" className={panel + ' mb-6 divide-y divide-zinc-800'}>
        {account.devices.length === 0 && <div className="flex items-center gap-5 px-6 py-7">
          <Monitor className="shrink-0 text-zinc-500" size={34} />
          <div><h2 className="mb-1 font-medium">Add another PC</h2><p className={hint}>Install NodeDesk on your other Windows PC, sign in with this account and choose <strong>Allow access</strong> there. It will appear here automatically.</p></div>
        </div>}
        {account.devices.map(d => <div key={d.id} className="flex items-center gap-4 p-5">
          <div className="relative rounded-xl bg-zinc-800 p-3 text-zinc-200"><Monitor size={23}/><span className={'absolute bottom-0 right-0 h-3.5 w-3.5 rounded-full border-2 border-zinc-900 ' + (d.online ? 'bg-emerald-300' : 'bg-zinc-600')}/></div>
          <div className="mr-auto min-w-0"><h2 className="truncate font-semibold">{d.name}</h2>
            <p className={hint}>{d.online ? 'Online' : 'Offline'} · {d.paired ? 'Saved' : 'Allow access there first'}</p>
          </div>
          {d.paired && d.online && <button disabled={disabled || !!account.active} className={link} onClick={() => void pair(d)}>Pair again</button>}
          <button disabled={!d.online || disabled || !!account.active} className={d.paired ? primary : secondary}
            onClick={() => d.paired ? void run('Opening ' + d.name, () => invoke('personal_connect', { id: d.id })) : void pair(d)}>
            {d.paired ? 'Connect' : 'Pair'}<ChevronRight size={16}/></button>
        </div>)}
      </section>
      <p className="mb-2 text-xs font-semibold uppercase tracking-widest text-zinc-500">This computer</p>
      <section className={panel + ' p-5'}>
        <div className="flex items-center gap-4">
          <Laptop size={24} className="text-zinc-400"/>
          <div className="mr-auto"><h2 className="font-semibold">{hostName}</h2><p className={hint}>{!account.hosting ? 'Personal hosting off' : account.running ? 'Sunshine service running' : 'Sunshine service stopped'}</p></div>
          {(!account.hosting || !account.running) && confirm !== 'enable' && <button disabled={disabled} className={secondary} onClick={() => setConfirm('enable')}>{account.hosting ? 'Restart host' : 'Allow access'}</button>}
        </div>
        {confirm === 'enable' && <div className="mt-4 border-t border-zinc-800 pt-4">
          <p className={hint}>Install or start the included Sunshine service on this PC. Paired computers can see your screen, use your keyboard and mouse, and reconnect while NodeDesk is closed. Existing Sunshine pairings remain valid.</p>
          <div className="mt-4 flex gap-4"><button className={primary} disabled={disabled} onClick={() => void run('Setting up Sunshine. Approve the Windows prompt.', () => invoke('personal_enable'), 'Ready. Choose Pair on your other PC.')}>Enable hosting</button>
            <button className={secondary} onClick={() => setConfirm(null)}>Cancel</button></div>
        </div>}
        {account.hosting && account.running && <>
          {account.managedHost ? <form className="mt-4 flex items-center gap-3 border-t border-zinc-800 pt-4" onSubmit={e => {
            e.preventDefault()
            if (incoming.length === 4) void run('Confirming this PC…', async () => { await invoke('personal_approve', { pin: incoming }); setIncoming('') }, 'PIN accepted. Finish pairing on your other computer.')
          }}>
            <label htmlFor="pin" className="mr-auto text-sm text-zinc-300">PIN shown on your other PC</label>
            <input id="pin" className="w-28 rounded-xl border border-zinc-700 bg-zinc-950 p-2 text-center font-mono text-lg tracking-widest focus:border-emerald-300" autoComplete="off" inputMode="numeric" placeholder="0000" maxLength={4} value={incoming} onChange={e => setIncoming(e.target.value.replace(/\D/g, ''))}/>
            <button disabled={disabled || incoming.length !== 4} className={primary}>Approve pairing</button>
          </form> : <p className={hint + ' mt-4'}>Your existing Sunshine installation manages pairing. Approve the PIN or revoke access at <span className="select-text">https://localhost:47990/pin</span> on this PC.</p>}
          <details className="mt-4 text-sm">
            <summary className="cursor-pointer font-medium text-zinc-300">Laptop and sign-out settings</summary>
            <label className="mt-4 flex items-center gap-3"><input type="checkbox" disabled={disabled} checked={account.keepAwake} onChange={e => { const enabled = e.target.checked; void run('Updating power settings…', () => invoke('personal_power', { enabled })) }}/>Prevent idle sleep on AC and recover an installed virtual display</label>
            <p className={hint + ' mt-2'}>Keep NodeDesk open for this feature. For a closed lid, set the Windows plugged-in lid action to “Do nothing”. {display && display.displayCount + ' active display(s). '}{display?.recoveryError} {!display?.vddInstalled && <button className={link} onClick={() => void api.openDriverSetup().catch(e => setError(String(e)))}>Optional virtual display driver ↗</button>}</p>
            <p className={hint + ' mt-4'}>Keep Tailscale connected after Windows sign-out. This affects the entire PC. Desktop availability depends on Windows and the display.</p>
            <div className="mt-2 flex gap-3">{[true, false].map(enabled => <button key={String(enabled)} className={secondary} disabled={disabled} onClick={() => void run('Updating Tailscale…', () => invoke('personal_unattended', { enabled }), enabled ? 'Tailscale will stay connected after sign-out.' : 'Tailscale unattended mode turned off.')}>{enabled ? 'Keep connected' : 'Turn off'}</button>)}</div>
          </details>
        </>}
      </section>
    </>}
    {account?.managedHost && <div className="mt-4 text-sm">
      {confirm !== 'revoke' ? <button className="text-rose-300 hover:underline" disabled={!!busy} onClick={() => setConfirm('revoke')}>Revoke all pairings on this PC</button> :
        <div className={panel + ' p-4'}><p className="mb-3 text-zinc-300">Remove all Sunshine clients, including LAN pairings, and end active Sunshine sessions? Sunshine and Tailscale will stay installed.</p>
          <div className="flex gap-3"><button className="rounded-xl bg-rose-300 px-4 py-2 font-semibold text-zinc-950" onClick={() => void run('Removing pairings…', () => invoke('personal_revoke'), 'All Sunshine clients removed. Pair again to restore access.')}>Revoke all</button><button className={secondary} onClick={() => setConfirm(null)}>Cancel</button></div>
        </div>}
    </div>}
    <p className="mt-5 text-xs leading-relaxed text-zinc-500">{signedIn ? 'Online shows Tailscale availability. Use its tray menu to switch accounts or sign out. Revoke pairings separately before giving away a PC.' : 'Helping someone else? Internet support uses a one-time code and requires their approval.'}</p>
  </main>
}
