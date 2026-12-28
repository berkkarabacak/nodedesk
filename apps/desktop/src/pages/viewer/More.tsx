import { Ellipsis, Sparkles, Volume2, VolumeX } from 'lucide-react'
import { Popup, usePopup } from '../../components/Menu'
import { Halves, Icon, Toggle } from '../../components/parts'
import { PICTURES } from '../../lib/words'
import type { Controls } from './Bar'

const row = 'flex h-10 w-full items-center gap-3 rounded-key px-3 text-left hover:bg-top'
/** A screen can have the name of its maker, and three such names do not fit beside each other. */
const wraps = 'space-y-1.5 px-3 [&>[role=radiogroup]]:flex-wrap [&_[role=radio]]:max-w-full [&_[role=radio]]:truncate'

/** What has no place in a narrow bar. */
export function More({ displays, display, onDisplay, look, onLook, helper }: Controls) {
  const { popup, opener } = usePopup('dialog')
  const Speaker = look.sound ? Volume2 : VolumeX
  return <>
    <Icon icon={Ellipsis} label="More" {...opener} className="aria-expanded:bg-high aria-expanded:text-ink" />
    {popup && (
      <Popup {...popup} label="More" className="w-[336px]">
        {displays.length > 1 && (
          <div className={`${wraps} pb-2 pt-1.5`}>
            <p aria-hidden="true" className="text-note text-soft">Screen</p>
            <Halves small label="Screen" options={displays.map(({ id, name }) => [String(id), name] as const)} value={String(display)} onChange={id => onDisplay(Number(id))} />
          </div>
        )}
        <div className={`${wraps} pb-3 ${displays.length > 1 ? '' : 'pt-1.5'}`}>
          <p aria-hidden="true" className="text-note text-soft">Picture</p>
          <Halves small label="Picture" options={PICTURES} value={look.quality} onChange={quality => onLook({ quality })} />
        </div>
        <label className={row}>
          <Speaker aria-hidden="true" size={17} /><span className="flex-1">Sound</span>
          <Toggle on={look.sound} onChange={sound => onLook({ sound })} />
        </label>
        {helper && (
          <button type="button" aria-pressed={helper.open} onClick={() => { popup.onClose(); helper.toggle() }} className={row}>
            <Sparkles aria-hidden="true" size={17} />AI helper
          </button>
        )}
      </Popup>
    )}
  </>
}
