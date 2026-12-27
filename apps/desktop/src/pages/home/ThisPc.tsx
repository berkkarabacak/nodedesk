import { Laptop, Monitor } from 'lucide-react'
import { useState } from 'react'
import { useAttempt } from '../../components/attempt'
import { Button, card, Title } from '../../components/parts'
import { thisPc, type Remote } from '../../lib/remote'
import type { Notice } from '../../lib/words'
import { Tile } from './Tile'
import { Update } from './Update'

/** The name of this PC, and whether the others can connect to it at the moment. */
export function ThisPc({ remote, offline }: { remote: Remote; offline: boolean }) {
  const { problem, busy, attempt } = useAttempt()
  const guest = remote.connected && (remote.devices.find(device => device.id === remote.connected)?.name ?? 'A device')

  // One title and one line in every state, so that nothing moves when it changes.
  const [title, text]: Notice = guest && remote.microphone ? [`${guest} is connected, its microphone is on`, 'Programs on this PC hear it in place of the PC\'s own microphone.']
    : guest ? [`${guest} is connected`, 'It sees this screen and can use the pointer and the keyboard.']
    : !remote.access ? ['Connections are turned off', 'No device can connect to this PC.']
    : offline ? ['This PC has no internet connection', 'Your devices can connect again as soon as it is back.']
    : ['Your devices can connect', 'They then see this screen and can use the pointer and the keyboard.']

  return (
    <section aria-labelledby="this-pc">
      <Title id="this-pc" className="mb-2 px-1 font-semibold text-quiet">This PC</Title>
      <div className={`${card} overflow-hidden transition-colors ${guest ? '!border-accent/50' : ''}`}>
        <div className={`flex flex-wrap items-center gap-4 p-5 transition-colors ${guest ? 'bg-accent/10' : ''}`}>
          <Tile icon={Monitor} light={!remote.access ? undefined : offline ? 'warn' : 'accent'} />
          <div className="min-w-0 flex-1 basis-52">
            <p className="break-words text-lg font-semibold leading-6">{remote.name}</p>
            <div role="status" className="mt-1">
              <p className={`break-words font-medium ${guest ? 'text-accent' : offline && remote.access ? 'text-warn' : ''}`}>{title}</p>
              <p className={`text-[13px] ${problem ? 'text-fail' : 'text-quiet'}`}>{problem || text}</p>
            </div>
          </div>
          {guest && <Button busy={busy} onClick={() => attempt(thisPc.end)}>End connection</Button>}
          {!guest && !remote.access && <Button look="main" busy={busy} onClick={() => attempt(() => thisPc.access(true))}>Allow connections</Button>}
        </div>
        <Lid sleeps={remote.access && remote.lidSleeps} />
        <Update className="border-t" />
      </div>
    </section>
  )
}

function Lid({ sleeps }: { sleeps: boolean }) {
  const { problem, busy, attempt } = useAttempt()
  const [asked, setAsked] = useState(false)
  // Another program or power plan can change it back while this is open.
  const done = asked && !sleeps
  if (!sleeps && !done) return null
  return (
    <div className="flex min-h-14 flex-wrap items-center justify-end gap-x-4 border-t border-line py-2 pl-5 pr-3 text-[13px] text-quiet">
      <Laptop aria-hidden="true" size={18} className="mx-[11px] shrink-0" />
      <p role={problem || done ? 'status' : undefined} className="flex-1 basis-52 text-balance">
        {problem || (done
          ? 'This PC now stays on with the lid closed while it is plugged in. To undo this, open Control Panel, then Power Options, then "Choose what closing the lid does".'
          : 'When you close the lid, this PC sleeps and your devices cannot reach it.')}
      </p>
      {!done && (
        <Button look="text" busy={busy} className="!text-accent" onClick={async () => setAsked(await attempt(thisPc.lid))}>
          Keep it on while plugged in
        </Button>
      )}
    </div>
  )
}
