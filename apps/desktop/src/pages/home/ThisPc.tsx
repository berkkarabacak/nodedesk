import { ChevronDown, Globe, Monitor, MonitorSmartphone, Smartphone, Unplug } from 'lucide-react'
import { useAttempt } from '../../components/attempt'
import { useFocusKept } from '../../components/focus'
import { useMenu } from '../../components/Menu'
import { Button, Tile, Toggle } from '../../components/parts'
import { thisPc, type Remote } from '../../lib/remote'
import { guest, reachable } from '../../lib/words'

/** With very large letters the words beside the switch take two short lines, and who is here gets a third one. */
const SHORT = '[@media(max-width:480px)]:w-24 [@media(max-width:480px)]:text-pretty [@media(max-width:480px)]:text-right'
const WHO = 'line-clamp-2 [@media(max-width:480px)]:line-clamp-3'
const WHAT = 'line-clamp-2 [@media(max-width:480px)]:line-clamp-1'

const symbol = ({ devices, visitors }: Remote, id: string) =>
  (visitors.some(visitor => visitor.id === id) ? Globe : devices.find(device => device.id === id)?.platform === 'android' ? Smartphone : Monitor)

/** Several devices are here, and each of them can be sent away alone. */
function Leaving({ remote, busy, end }: { remote: Remote; busy: boolean; end: (id?: string) => void }) {
  const { menu, opener } = useMenu('Who to disconnect', [
    ...remote.connected.map(id => ({ icon: symbol(remote, id), label: `Disconnect ${guest(remote, id)}`, onSelect: () => end(id) })),
    { icon: Unplug, label: 'Disconnect all', onSelect: () => end() },
  ], 'w-72')
  return <><Button busy={busy} {...opener}>Disconnect<ChevronDown aria-hidden="true" size={17} /></Button>{menu}</>
}

/** Always at the lower edge: whether others can come in, and who is in. */
export function ThisPc({ remote, offline }: { remote: Remote; offline: boolean }) {
  const { problem, busy, attempt } = useAttempt()
  const kept = useFocusKept()
  const [title, text, beside] = reachable(remote, offline)
  const { connected } = remote
  const [here, several] = [connected.length > 0, connected.length > 1]
  const end = (id?: string) => void attempt(() => thisPc.end(id))
  const shut = !here && !remote.access

  return (
    <section aria-label="This PC" {...kept} className={`flex min-h-16 shrink-0 items-center gap-3 border-t px-6 py-2.5 transition-colors wide:px-page low:min-h-14 low:py-1.5 ${here ? 'border-accent-deep bg-accent-deep' : 'border-line bg-low'}`}>
      <Tile small icon={several ? MonitorSmartphone : here ? symbol(remote, connected[0]) : Monitor} strong={here} />
      <div role="status" className="min-w-0 flex-1">
        <p title={title} className={`break-words font-semibold ${here ? `${WHO} text-accent` : 'line-clamp-2'}`}>{title}</p>
        <p title={problem || text} className={`${here && !problem ? WHAT : 'line-clamp-2'} break-words text-note ${problem ? 'text-fail' : here ? 'text-accent-soft' : shut ? 'text-warn' : 'text-quiet'}`}>{problem || text}</p>
      </div>
      {several ? <Leaving remote={remote} busy={busy} end={end} />
        : here ? <Button busy={busy} onClick={() => end()}>End connection</Button> : (
          <label className="flex shrink-0 items-center gap-3">
            <span className={`${SHORT} ${shut || offline ? 'text-warn' : 'text-soft'}`}>{beside}</span>
            <Toggle on={remote.access} aria-label="Allow connections to this PC" onChange={on => busy || void attempt(() => thisPc.access(on))} />
          </label>
        )}
    </section>
  )
}
