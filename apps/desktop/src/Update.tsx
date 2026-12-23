import { useEffect, useState } from 'react'
import { api, type UpdateStatus } from './lib/api'

/** Updates install on their own. This only says so and offers to do it now. */
export default function Update() {
  const [status, setStatus] = useState<UpdateStatus>()
  const [error, setError] = useState('')
  const [starting, setStarting] = useState(false)
  useEffect(() => {
    const check = () => void api.updateStatus().then(setStatus).catch(() => {})
    check()
    const timer = window.setInterval(check, 15_000)
    return () => window.clearInterval(timer)
  }, [])

  if (!status?.phase) return null
  const restart = async () => {
    setStarting(true); setError('')
    try { await api.installUpdate() }
    catch (e) { setError(String(e)); setStarting(false) }
  }
  return <aside aria-label="NodeDesk update" className="sticky bottom-0 z-20 flex items-center gap-4 border-t border-zinc-800 bg-zinc-900 px-8 py-3 text-sm text-zinc-300">
    <p role="status" className="mr-auto">{error ||
      (status.phase === 'downloading' ? `Downloading NodeDesk ${status.version} · ${status.percent}%` :
        status.phase === 'ready' ? `NodeDesk ${status.version} is ready. It installs when you close NodeDesk or step away.` :
          `NodeDesk ${status.version} could not be installed. Download it from the NodeDesk website.`)}</p>
    {status.phase === 'ready' && <button disabled={starting} onClick={() => void restart()}
      className="shrink-0 rounded-xl border border-zinc-700 px-4 py-2 font-medium text-zinc-100 hover:bg-zinc-800 disabled:opacity-50">
      {starting ? 'Restarting…' : 'Restart now'}</button>}
  </aside>
}
