/** A phone, a PC and a laptop that know each other. The two at the side can be `missing`. */
export function Drawing({ missing = false, busy = false, className = '' }: { missing?: boolean; busy?: boolean; className?: string }) {
  const others = missing ? 'stroke-zinc-600 [stroke-dasharray:3_4]' : 'stroke-zinc-400'
  return (
    <svg aria-hidden="true" viewBox="0 0 240 84" fill="none" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className={className}>
      <rect x="16" y="30" width="26" height="46" rx="6" className={others} />
      <path d="M26 69h6" className={others} />
      <rect x="82" y="6" width="76" height="52" rx="7" className="fill-card stroke-zinc-400" />
      <path d="M120 58v14M103 74h34" className="stroke-zinc-400" />
      <path d="M112 41V23l16 18V23" strokeWidth="4" strokeLinejoin="miter" strokeLinecap="butt" className="stroke-accent" />
      <rect x="196" y="42" width="38" height="27" rx="5" className={others} />
      <path d="M191 76h48" className={others} />
      {!missing && (
        <path d="M51.5 49h21.5M166.5 49h21.5" strokeWidth="3.5" className={`stroke-accent [stroke-dasharray:0_7] ${busy ? 'animate-flow' : ''}`} />
      )}
    </svg>
  )
}
