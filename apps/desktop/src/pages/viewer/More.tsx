import { Camera, Ellipsis, MonitorOff, Sparkles, Speaker, Volume2, VolumeX } from 'lucide-react'
import { Popup, usePopup } from '../../components/Menu'
import { Halves, Icon, Toggle } from '../../components/parts'
import { dark as darkness, KEYS, PICTURES, SAVE_PICTURE, silent, SIZES } from '../../lib/words'
import type { Controls } from './Bar'

const row = 'flex h-10 w-full items-center gap-3 rounded-key px-3 text-left hover:bg-top'
const title = 'text-note text-soft'
/** A screen can have the name of its maker, and three such names do not fit beside each other. */
const wraps = 'space-y-1.5 px-3 pb-2.5 [&>[role=radiogroup]]:flex-wrap [&_[role=radio]]:max-w-full [&_[role=radio]]:flex-auto [&_[role=radio]]:truncate'

/** What is needed less often, and in a narrow window also what has no place in the bar. */
export function More({
  pc, displays, display, onDisplay, look, onLook, silences, dark, zoom, onZoom, onKeys, onPicture, helper, wide,
}: Controls & { wide: boolean }) {
  const { popup, opener } = usePopup('dialog')
  const Sound = look.sound ? Volume2 : VolumeX
  const [quiet, why] = silent(pc)
  const [black, about] = darkness(pc)
  return <>
    <Icon icon={Ellipsis} label="More" {...opener} className="aria-expanded:bg-high aria-expanded:text-ink" />
    {popup && (
      <Popup {...popup} label="More" className="w-[368px] !pt-3">
        {!wide && displays.length > 1 && (
          <div className={wraps}>
            <p aria-hidden="true" className={title}>Screen</p>
            <Halves small label="Screen" options={displays.map(({ id, name }) => [String(id), name] as const)} value={String(display)} onChange={id => onDisplay(Number(id))} />
          </div>
        )}
        {!wide && (
          <div className={wraps}>
            <p aria-hidden="true" className={title}>Picture</p>
            <Halves small label="Picture" options={PICTURES} value={look.quality} onChange={quality => onLook({ quality })} />
          </div>
        )}
        <div className={wraps}>
          <p aria-hidden="true" className={title}>Size</p>
          <Halves small label="Size" options={SIZES} value={zoom} onChange={onZoom} />
        </div>
        <div role="group" aria-label="Keys" className={wraps}>
          <p aria-hidden="true" className={title}>Keys</p>
          <div className="flex flex-wrap gap-1.5">
            {KEYS.map(([name, keys, vks]) => (
              <button
                key={name} type="button" title={keys} aria-description={keys} onClick={() => { popup.onClose(); onKeys(vks) }}
                className="h-8 rounded-key border border-line px-2.5 text-note hover:bg-top"
              >
                {name}
              </button>
            ))}
          </div>
        </div>
        <button type="button" onClick={() => { popup.onClose(); onPicture() }} className={row}>
          <Camera aria-hidden="true" size={17} />{SAVE_PICTURE}
        </button>
        {!wide && (
          <label className={row}>
            <Sound aria-hidden="true" size={17} /><span className="flex-1">Sound</span>
            <Toggle on={look.sound} onChange={sound => onLook({ sound })} />
          </label>
        )}
        {silences && (
          <label className="flex w-full items-center gap-3 rounded-key px-3 py-2 text-left hover:bg-top">
            <Speaker aria-hidden="true" size={17} className="shrink-0" />
            <span className="flex-1">{quiet}<span className="block text-note text-soft">{why}</span></span>
            <Toggle aria-label={quiet} aria-description={why} on={!!look.silent} onChange={silent => onLook({ silent })} />
          </label>
        )}
        {dark && (
          <label className="flex w-full items-center gap-3 rounded-key px-3 py-2 text-left hover:bg-top">
            <MonitorOff aria-hidden="true" size={17} className="shrink-0" />
            <span className="flex-1">{black}<span className="block text-note text-soft">{about}</span></span>
            <Toggle aria-label={black} aria-description={about} on={dark.on} onChange={dark.turn} />
          </label>
        )}
        {!wide && helper && (
          <button type="button" aria-pressed={helper.open} onClick={() => { popup.onClose(); helper.toggle() }} className={row}>
            <Sparkles aria-hidden="true" size={17} />AI helper
          </button>
        )}
      </Popup>
    )}
  </>
}
