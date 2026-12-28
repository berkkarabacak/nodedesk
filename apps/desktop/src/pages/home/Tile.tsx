import type { LucideIcon } from 'lucide-react'

/** `before`: that was so some time ago. `asking`: nobody knows, and it is being asked. */
export type Light = 'accent' | 'warn' | 'before' | 'asking'
const looks: Record<Light, string> = {
  accent: 'bg-accent', warn: 'bg-warn', before: 'bg-ground ring-2 ring-inset ring-quiet', asking: 'animate-breathe bg-ground ring-2 ring-inset ring-quiet',
}

/** The picture of a device. With a full light, somebody can connect to it. A ring only says that it was so before. */
export function Tile({ icon: Icon, light }: { icon: LucideIcon; light?: Light }) {
  return (
    <span aria-hidden="true" className="relative grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-ground text-quiet">
      <Icon size={19} />
      {light && <span className="absolute -bottom-1 -right-1 h-4 w-4 rounded-full bg-card p-1"><span data-light={light} className={`block h-2 w-2 rounded-full ${looks[light]}`} /></span>}
    </span>
  )
}
