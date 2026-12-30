import { Monitor, Smartphone } from 'lucide-react'
import { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import type { Device } from '../lib/remote'
import { grey, sending, standing, WHICH, type Around } from '../lib/words'
import { Button, Dialog, Status } from './parts'

/** The first answer of a question is Cancel. Here the focus begins at what most people want. */
function useStart() {
  const start = useRef<HTMLDivElement>(null)
  useEffect(() => start.current?.querySelector<HTMLElement>('[data-start]')?.focus(), [])
  return start
}

/** Wider than other questions, because three buttons or a name and its state stand beside each other. */
const Wide = ({ children }: { children: ReactNode }) => <div className="contents [&>dialog]:w-[30rem]">{children}</div>

type SendToProps = {
  pc: string
  /** In the window of that PC, where files can be dropped on its picture. */
  inside?: boolean
  phone?: boolean
  /** Windows has one window for files and another one for folders. */
  onChoose: (folder: boolean) => void
  onClose: () => void
}

/** What "Send files" asks. */
export function SendTo({ pc, inside, phone, onChoose, onClose }: SendToProps) {
  const start = useStart()
  const words = useId()
  const [title, text, more] = sending(pc, inside, phone)
  return (
    <Wide>
      <Dialog title={title} aria-describedby={words} onClose={onClose}>
        <div id={words} className="mt-2 space-y-3 text-pretty text-soft"><p>{text}</p>{more && <p>{more}</p>}</div>
        <div ref={start} className="mt-6 flex flex-wrap justify-end gap-2">
          <Button look="text" onClick={onClose}>Cancel</Button>
          <Button onClick={() => onChoose(true)}>Choose a folder</Button>
          <Button look="main" data-start onClick={() => onChoose(false)}>Choose files</Button>
        </div>
      </Dialog>
    </Wide>
  )
}

type WhichProps = { devices: Device[]; around: (device: Device) => Around; onChoose: (device: Device) => void; onClose: () => void }

/** One click on a device is enough. Those that cannot take files are there too, and say why. */
export function Which({ devices, around, onChoose, onClose }: WhichProps) {
  const start = useStart()
  const [reason, setReason] = useState('')
  const first = devices.find(pc => !grey(pc, around(pc)))
  return (
    <Wide>
      <Dialog title={WHICH} onClose={onClose}>
        <div ref={start}>
          <ul className="m-0 mt-4 list-none space-y-0.5 p-0 [&>*:first-child>*]:rounded-t-tile [&>*:last-child>*]:rounded-b-tile">
            {devices.map(pc => {
              const Symbol = pc.platform === 'windows' ? Monitor : Smartphone
              const why = grey(pc, around(pc))
              const [light, words] = standing(pc, around(pc))
              return (
                <li key={pc.id}>
                  <button
                    type="button" aria-disabled={!!why || undefined} aria-description={why ?? undefined} title={why ?? undefined} data-start={pc === first || undefined}
                    onClick={() => (why ? setReason(why) : onChoose(pc))}
                    className={`flex min-h-14 w-full items-center gap-3 rounded border border-transparent px-4 py-2 text-left transition-colors duration-100 ${why ? 'bg-top/30' : 'bg-top hover:bg-card'}`}
                  >
                    <Symbol aria-hidden="true" size={20} className="shrink-0 text-soft" />
                    <span className="flex min-w-0 flex-1 flex-wrap items-center gap-x-3">
                      <span title={pc.name} className="line-clamp-2 min-w-0 flex-1 basis-32 break-words font-semibold">{pc.name}</span>
                      <Status light={light}>{words}</Status>
                    </span>
                  </button>
                </li>
              )
            })}
          </ul>
        </div>
        <div className="mt-4 flex items-center justify-end gap-3">
          <p role="status" className="min-w-0 flex-1 text-pretty text-note text-soft">{reason}</p>
          <Button look="text" onClick={onClose}>Cancel</Button>
        </div>
      </Dialog>
    </Wide>
  )
}
