import { Ellipsis, Monitor, Smartphone } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { useAttempt } from '../../components/attempt'
import { Button, card, Dialog, field, Question } from '../../components/parts'
import { devices as others, type Device, type Remote } from '../../lib/remote'
import { nobody, removing, whereabouts } from '../../lib/words'
import { Drawing } from './Drawing'
import { Tile, type Light } from './Tile'

/** How long a device that was just added stands out. */
const NEW = 8000
/** The account keeps this many letters, or fewer of those that need more room. */
const LONGEST = 64

export type Pc = Pick<Device, 'id' | 'name'>

/** The other devices of the account. */
export function Devices({ remote: { devices, account, connected, asking }, offline, onOpen }: { remote: Remote; offline: boolean; onOpen: (pc: Pc) => void }) {
  const { rows, added } = useRows(devices)
  const [chosen, setChosen] = useState('')
  const device = devices.find(one => one.id === chosen)
  const heading = useRef<HTMLHeadingElement>(null)
  useMinutes()

  // Whoever had the focus on a device that is gone now goes on at the top of the list.
  useEffect(() => {
    if (document.activeElement === document.body) heading.current?.focus({ preventScroll: true })
  }, [devices.length])
  useEffect(() => {
    if (!device) setChosen('')
  }, [device])

  return (
    <section aria-labelledby="devices">
      <div className="mb-2 flex items-baseline justify-between gap-6 px-1">
        <h2 ref={heading} id="devices" tabIndex={-1} className="shrink-0 font-semibold text-quiet">Your devices</h2>
        {account.email && <p title={account.email} className="truncate text-[13px] text-quiet"><span className="sr-only">Signed in as </span>{account.email}</p>}
      </div>
      <p role="status" className="sr-only">{added.map(one => `${one.name} was added to your devices.`).join(' ')}</p>
      {devices.length === 0
        ? <Nobody />
        : <ul className={`${card} divide-y divide-line overflow-hidden`}>
            {rows.map(one => (
              <Row
                // Without internet, silence says nothing about the others. An answer still does.
                key={one.id} device={offline && one.here === 'no' ? { ...one, here: null } : one} connected={one.id === connected}
                isNew={added.includes(one)} asking={asking} offline={offline}
                onOpen={() => onOpen(one)} onEdit={() => setChosen(one.id)}
              />
            ))}
          </ul>}
      {device && <Edit key={device.id} device={device} onClose={() => setChosen('')} />}
    </section>
  )
}

function Row({ device, connected, isNew, asking, offline, onOpen, onEdit }: {
  device: Device; connected: boolean; isNew: boolean; asking: boolean; offline: boolean; onOpen: () => void; onEdit: () => void
}) {
  const { name, platform, here } = device
  return (
    <li className={`flex flex-wrap items-center gap-x-4 gap-y-2 py-3 pl-5 pr-3 transition-colors duration-1000 ${isNew ? 'bg-accent/15' : ''}`}>
      <Tile icon={platform === 'windows' ? Monitor : Smartphone} light={light(device, connected, asking)} />
      <div className="min-w-0 flex-1 basis-36">
        <p className="break-words font-medium">{name}</p>
        <p className={`text-[13px] ${connected || isNew ? 'text-accent' : 'text-quiet'}`}>{isNew ? 'Added just now' : whereabouts(device, connected, offline)}</p>
      </div>
      <div className="ml-auto flex items-center gap-1.5">
        {platform === 'windows' && <Button look={here === 'yes' ? 'main' : 'plain'} aria-label={`Connect to ${name}`} onClick={onOpen}>Connect</Button>}
        <Button look="text" title="Rename or remove" aria-label={`Rename or remove ${name}`} onClick={onEdit} className="!px-2.5"><Ellipsis aria-hidden="true" size={18} /></Button>
      </div>
    </li>
  )
}

function light({ platform, here, last }: Device, connected: boolean, asking: boolean): Light | undefined {
  if (connected || here === 'yes') return 'accent'
  if (platform !== 'windows' || here) return undefined
  return asking ? 'asking' : last?.here === 'yes' ? 'before' : undefined
}

function Nobody() {
  return (
    <div className={`${card} px-6 py-9 text-center`}>
      <Drawing missing className="mx-auto w-44" />
      <p className="mt-5 text-base font-semibold">{nobody[0]}</p>
      <p className="mx-auto mt-1.5 max-w-md text-balance leading-relaxed text-quiet">{nobody[1]}</p>
    </div>
  )
}

function Edit({ device: { id, name }, onClose }: { device: Device; onClose: () => void }) {
  const { problem, busy, attempt } = useAttempt()
  const [text, setText] = useState(name)
  const [leaving, setLeaving] = useState(false)

  // Whoever cancels does not want it any more. If Google has heard of it already, the list shows that.
  const stop = () => void others.cancel().catch(() => {})
  function close() {
    if (busy) stop()
    onClose()
  }

  if (leaving) {
    const [title, words] = removing(name)
    return <Question key="remove" title={title} text={words} no="Keep" yes="Remove" doing="Removing…" action={() => others.remove(id)} stop={stop} onClose={onClose} />
  }
  async function save() {
    if (text.trim() === name || await attempt(() => others.rename(id, text.trim()))) onClose()
  }
  return (
    <Dialog key="rename" title={name} onClose={close}>
      <form onSubmit={event => { event.preventDefault(); void save() }}>
        <label className="mt-4 block text-quiet">
          Name on all your devices
          <input
            value={text} maxLength={LONGEST} readOnly={busy} spellCheck={false} aria-describedby="name-hint"
            onFocus={event => event.target.select()} onChange={event => setText(event.target.value)} className={`${field} mt-1.5 text-ink`}
          />
        </label>
        <p id="name-hint" role={problem ? 'alert' : undefined} className={`mt-2 text-[13px] ${problem ? 'text-fail' : 'text-quiet'}`}>
          {problem || 'Leave it empty for its own name.'}
        </p>
        <div className="mt-5 flex flex-wrap justify-end gap-2">
          <Button look="text" disabled={busy} onClick={() => setLeaving(true)} className="-ml-3.5 mr-auto !text-fail">Remove</Button>
          <Button onClick={close}>Cancel</Button>
          <Button look="main" type="submit" busy={busy} className="w-24">{busy ? 'Saving…' : 'Save'}</Button>
        </div>
      </form>
    </Dialog>
  )
}

/** Shows everything again every minute, because the list says how long ago something was. */
function useMinutes() {
  const [, setMinutes] = useState(0)
  useEffect(() => {
    const timer = setInterval(() => setMinutes(minutes => minutes + 1), 60_000)
    return () => clearInterval(timer)
  }, [])
}

/**
 * The rows keep their places while somebody looks at them, also when a device
 * is used meanwhile. What comes later goes to the end and stands out for a while.
 */
function useRows(devices: Device[]) {
  const ids = devices.map(device => device.id)
  const [places, setPlaces] = useState(ids)
  const [added, setAdded] = useState<string[]>([])
  const left = places.filter(id => ids.includes(id))
  const fresh = ids.filter(id => !places.includes(id))
  if (fresh.length || left.length < places.length) setPlaces([...left, ...fresh])
  if (fresh.length) setAdded(fresh)

  useEffect(() => {
    if (!added.length) return
    const timer = setTimeout(setAdded, NEW, [])
    return () => clearTimeout(timer)
  }, [added])
  return {
    rows: [...devices].sort((a, b) => places.indexOf(a.id) - places.indexOf(b.id)),
    added: devices.filter(device => added.includes(device.id)),
  }
}
