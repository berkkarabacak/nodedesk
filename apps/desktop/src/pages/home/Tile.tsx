import type { LucideIcon } from 'lucide-react'

/** The picture of a device. With a light, somebody can connect to it. */
export function Tile({ icon: Icon, light }: { icon: LucideIcon; light?: 'accent' | 'warn' }) {
  return (
    <span aria-hidden="true" className="relative grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-ground text-quiet">
      <Icon size={19} />
      {light && <span className={`absolute -bottom-1 -right-1 h-4 w-4 rounded-full border-4 border-card ${light === 'warn' ? 'bg-warn' : 'bg-accent'}`} />}
    </span>
  )
}
