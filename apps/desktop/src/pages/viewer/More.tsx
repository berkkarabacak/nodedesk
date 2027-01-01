import { AppWindow, Camera, ChevronRight, Clipboard, Ellipsis, FileDown, MonitorOff, PanelTop, Sparkles, Volume2, VolumeX } from 'lucide-react'
import { Popup, usePopup } from '../../components/Menu'
import { Halves, Icon, Toggle } from '../../components/parts'
import { BACK_TO_TABS, dark as darkness, GET, KEYS, OWN_WINDOW, road as goes, SAVE_PICTURE, SIZES } from '../../lib/words'
import { useState } from 'react'
import { sounding, type Controls } from './Bar'
import { ClipboardPanel } from './Clipboard'
import { SoundPanel } from './Sound'

const row = 'flex h-10 w-full items-center gap-3 rounded-key px-3 text-left hover:bg-top'
const title = 'text-note text-soft'
/** A screen can have the name of its maker, and three such names do not fit beside each other. */
const wraps = 'space-y-1.5 px-3 pb-2.5 [&>[role=radiogroup]]:flex-wrap [&_[role=radio]]:max-w-full [&_[role=radio]]:flex-auto [&_[role=radio]]:truncate'

/** What is needed less often, and in a narrow window also what has no place in the bar. */
export function More({ wide, ...controls }: Controls & { wide: boolean }) {
  const { pc, displays, display, onDisplay, look, dark, zoom, onZoom, onKeys, mine, onPicture, onGet, helper, road, move } = controls
  const { popup, opener } = usePopup('dialog')
  const [page, setPage] = useState<'More' | 'Sound' | 'Clipboard'>('More')
  const Sound = look.sound ? Volume2 : VolumeX
  const Place = move?.own ? PanelTop : AppWindow
  const [black, about] = darkness(pc)
  return <>
    <Icon icon={Ellipsis} label="More" {...opener} onClick={() => { setPage('More'); opener.onClick() }} className="aria-expanded:bg-high aria-expanded:text-ink" />
    {/* Another one opens in the same place, so that it has the right height and gets the focus. */}
    {popup && page !== 'More' && (
      <Popup key={page} {...popup} label={page} className="w-[400px] !p-0">
        {page === 'Sound' ? <SoundPanel {...controls} /> : <ClipboardPanel {...controls.clipboard} />}
      </Popup>
    )}
    {popup && page === 'More' && (
      <Popup {...popup} label="More" className="w-[368px] !pt-3">
        {!wide && displays.length > 1 && (
          <div className={wraps}>
            <p aria-hidden="true" className={title}>Screen</p>
            <Halves small label="Screen" options={displays.map(({ id, name }) => [String(id), name] as const)} value={String(display)} onChange={id => onDisplay(Number(id))} />
          </div>
        )}
        <div className={wraps}>
          <p aria-hidden="true" className={title}>Size</p>
          <Halves small label="Size" options={SIZES} value={zoom} onChange={onZoom} />
        </div>
        <div role="group" aria-label="Keys" className={wraps}>
          <p aria-hidden="true" className={title}>Keys</p>
          <div className="flex flex-wrap gap-1.5">
            {[...KEYS, ...mine.map(({ name, keys }): (typeof KEYS)[number] => [name, 'Your own shortcut', keys])].map(([name, keys, vks], at) => (
              <button
                key={at} type="button" title={keys} aria-description={keys} onClick={() => { popup.onClose(); onKeys(vks) }}
                className="h-8 max-w-full truncate rounded-key border border-line px-2.5 text-note hover:bg-top"
              >
                {name}
              </button>
            ))}
          </div>
        </div>
        <button type="button" onClick={() => { popup.onClose(); onPicture() }} className={row}>
          <Camera aria-hidden="true" size={17} />{SAVE_PICTURE}
        </button>
        {move && (
          <button type="button" onClick={() => { popup.onClose(); move.go() }} className={row}>
            <Place aria-hidden="true" size={17} />{move.own ? BACK_TO_TABS : OWN_WINDOW}
          </button>
        )}
        {!wide && onGet && (
          <button type="button" aria-description={GET[1]} onClick={() => { popup.onClose(); onGet() }} className={row}>
            <FileDown aria-hidden="true" size={17} />{GET[0]}
          </button>
        )}
        {!wide && <>
          <button type="button" onClick={() => setPage('Sound')} className={row}>
            <Sound aria-hidden="true" size={17} /><span className="flex-1">{sounding(controls)}</span>
            <ChevronRight aria-hidden="true" size={16} className="text-quiet" />
          </button>
          <button type="button" onClick={() => setPage('Clipboard')} className={row}>
            <Clipboard aria-hidden="true" size={17} /><span className="flex-1">Clipboard</span>
            <ChevronRight aria-hidden="true" size={16} className="text-quiet" />
          </button>
        </>}
        {dark && (
          <label className="flex w-full items-center gap-3 rounded-key px-3 py-2 text-left hover:bg-top">
            <MonitorOff aria-hidden="true" size={17} className="shrink-0" />
            <span className="flex-1">{black}<span className="block text-note text-soft">{about}</span></span>
            <Toggle aria-label={black} aria-description={about} on={dark.on} onChange={dark.turn} />
          </label>
        )}
        {helper && (
          <button type="button" aria-pressed={helper.open} onClick={() => { popup.onClose(); helper.toggle() }} className={row}>
            <Sparkles aria-hidden="true" size={17} />AI helper
          </button>
        )}
        {road && <p data-road={road} className="mt-1 border-t border-line px-3 pb-1 pt-2.5 text-note text-soft">{goes(road, pc)}</p>}
      </Popup>
    )}
  </>
}
