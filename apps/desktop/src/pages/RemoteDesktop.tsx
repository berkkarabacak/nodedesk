import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState, type FormEvent } from 'react'
import { useAttempt } from '../components/attempt'
import { Button, card, field, Page } from '../components/parts'
import { sentence } from '../lib/remote'

const check = 'flex items-center gap-2.5'
const box = 'h-4 w-4 accent-accent'

/** Opens the remote desktop program of Windows. The connection has nothing to do with the rest of NodeDesk. */
export default function RemoteDesktop({ onBack }: { onBack: () => void }) {
  const { problem, busy, attempt, setProblem } = useAttempt()
  const [address, setAddress] = useState('')
  const [remember, setRemember] = useState(false)
  const [microphone, setMicrophone] = useState(false)
  const [clipboard, setClipboard] = useState(false)
  const [opened, setOpened] = useState(false)

  useEffect(() => {
    void invoke<string | null>('rdp_remembered').then(pc => {
      if (!pc) return
      // Somebody may have been faster.
      setAddress(typed => typed || pc)
      setRemember(true)
    }, () => {})
  }, [])

  const save = (pc: string | null) => void invoke('rdp_remember', { pc }).catch(error => setProblem(sentence(error)))

  function keep(on: boolean) {
    setRemember(on)
    if (!on) save(null)
  }

  async function connect(event: FormEvent) {
    event.preventDefault()
    const value = address.trim()
    if (!value || busy) return
    setOpened(false)
    const done = await attempt(() => invoke('rdp_connect', { target: { kind: 'direct', value }, microphone, clipboard }))
    // What is shared is decided anew for every connection.
    setMicrophone(false)
    setClipboard(false)
    if (done && remember) save(value)
    setOpened(done)
  }

  return (
    <Page title="Windows Remote Desktop" onBack={onBack}>
      <form onSubmit={connect} className={`${card} space-y-5 p-6`}>
        <p className="leading-relaxed text-quiet">
          This opens the remote desktop program that is part of Windows. The other PC needs Windows Pro, Enterprise,
          Education or Server, with Remote Desktop turned on. Both PCs must be in the same network.
        </p>
        <label className="block">
          <span className="font-medium">Name or address of the PC</span>
          <input
            value={address} maxLength={63} placeholder="For example OFFICE-PC or 192.168.1.20" autoComplete="off" spellCheck={false}
            onChange={event => { setAddress(event.target.value); setOpened(false) }} className={`${field} mt-2`}
          />
        </label>
        <fieldset className="space-y-3">
          <label className={check}><input type="checkbox" className={box} checked={remember} onChange={event => keep(event.target.checked)} />Remember this PC</label>
          <label className={check}><input type="checkbox" className={box} checked={microphone} onChange={event => setMicrophone(event.target.checked)} />Use my microphone there</label>
          <label className={check}><input type="checkbox" className={box} checked={clipboard} onChange={event => setClipboard(event.target.checked)} />Share the clipboard</label>
          {clipboard && <p className="text-[13px] text-warn">Both PCs can then read what is copied, also files and what was copied before.</p>}
        </fieldset>
        <div className="flex flex-wrap items-center gap-2">
          <Button look="main" type="submit" disabled={!address.trim() || busy}>{busy ? 'Opening…' : 'Open Remote Desktop'}</Button>
          <Button look="text" onClick={() => attempt(() => invoke('rdp_settings'))}>Remote Desktop settings of this PC</Button>
        </div>
        {problem && <p role="alert" className="text-fail">{problem}</p>}
        {opened && <p role="status" className="text-quiet">Remote Desktop is open. Windows asks you to sign in there.</p>}
      </form>
    </Page>
  )
}
