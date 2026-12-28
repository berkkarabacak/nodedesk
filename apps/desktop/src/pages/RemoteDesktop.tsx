import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState, type FormEvent } from 'react'
import { useAttempt } from '../components/attempt'
import { Group } from '../components/Group'
import { Button, field, Page, Switch } from '../components/parts'
import { sentence } from '../lib/remote'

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
      <form onSubmit={connect} className="space-y-5">
        <p className="max-w-[80ch] text-pretty text-soft">
          This opens the remote desktop program that is part of Windows. The other PC needs Windows Pro, Enterprise,
          Education or Server, with Remote Desktop turned on. Both PCs must be in the same network.
        </p>
        <Group>
          <label className="block border border-transparent bg-card px-5 pb-5 pt-4">
            <span className="font-semibold">Name or address of the PC</span>
            <input
              value={address} maxLength={63} placeholder="For example OFFICE-PC or 192.168.1.20" autoComplete="off" spellCheck={false}
              onChange={event => { setAddress(event.target.value); setOpened(false) }} className={`${field} mt-2`}
            />
          </label>
          <Switch label="Remember this PC" on={remember} onChange={keep} />
          <Switch label="Use my microphone there" on={microphone} onChange={setMicrophone} />
          <Switch
            label="Share the clipboard" on={clipboard} onChange={setClipboard}
            hint={<span className={clipboard ? 'text-warn' : ''}>Both PCs can then read what is copied, also files and what was copied before.</span>}
          />
        </Group>
        <div className="flex flex-wrap items-center gap-2">
          <Button look="main" type="submit" disabled={!address.trim()} busy={busy}>{busy ? 'Opening…' : 'Open Remote Desktop'}</Button>
          <Button look="text" onClick={() => attempt(() => invoke('rdp_settings'))}>Remote Desktop settings of this PC</Button>
        </div>
        {problem && <p role="alert" className="text-pretty text-fail">{problem}</p>}
        {opened && <p role="status" className="text-soft">Remote Desktop is open. Windows asks you to sign in there.</p>}
      </form>
    </Page>
  )
}
