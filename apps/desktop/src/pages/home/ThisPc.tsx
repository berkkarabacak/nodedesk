import { Monitor, Smartphone } from 'lucide-react'
import { useAttempt } from '../../components/attempt'
import { useFocusKept } from '../../components/focus'
import { Button, Tile, Toggle } from '../../components/parts'
import { thisPc, type Remote } from '../../lib/remote'
import { reachable } from '../../lib/words'

/** With very large letters the words beside the switch take two short lines, and who is here gets a third one. */
const SHORT = '[@media(max-width:480px)]:w-24 [@media(max-width:480px)]:text-pretty [@media(max-width:480px)]:text-right'
const WHO = 'line-clamp-2 [@media(max-width:480px)]:line-clamp-3'
const WHAT = 'line-clamp-2 [@media(max-width:480px)]:line-clamp-1'

/** Always at the lower edge: whether others can come in, and who is in. */
export function ThisPc({ remote, offline }: { remote: Remote; offline: boolean }) {
  const { problem, busy, attempt } = useAttempt()
  const kept = useFocusKept()
  const [title, text, beside] = reachable(remote, offline)
  const guest = !!remote.connected
  const phone = remote.devices.find(device => device.id === remote.connected)?.platform === 'android'
  const shut = !guest && !remote.access

  return (
    <section aria-label="This PC" {...kept} className={`flex min-h-16 shrink-0 items-center gap-3 border-t px-6 py-2.5 transition-colors wide:px-page low:min-h-14 low:py-1.5 ${guest ? 'border-accent-deep bg-accent-deep' : 'border-line bg-low'}`}>
      <Tile small icon={phone ? Smartphone : Monitor} strong={guest} />
      <div role="status" className="min-w-0 flex-1">
        <p title={title} className={`break-words font-semibold ${guest ? `${WHO} text-accent` : 'line-clamp-2'}`}>{title}</p>
        <p title={problem || text} className={`${guest && !problem ? WHAT : 'line-clamp-2'} break-words text-note ${problem ? 'text-fail' : guest ? 'text-accent-soft' : shut ? 'text-warn' : 'text-quiet'}`}>{problem || text}</p>
      </div>
      {guest
        ? <Button busy={busy} onClick={() => attempt(thisPc.end)}>End connection</Button>
        : (
          <label className="flex shrink-0 items-center gap-3">
            <span className={`${SHORT} ${shut || offline ? 'text-warn' : 'text-soft'}`}>{beside}</span>
            <Toggle on={remote.access} aria-label="Allow connections to this PC" onChange={on => busy || void attempt(() => thisPc.access(on))} />
          </label>
        )}
    </section>
  )
}
