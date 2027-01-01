import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { ClipboardPanel } from '@desktop/pages/viewer/Clipboard'
import { SoundPanel } from '@desktop/pages/viewer/Sound'
import type { SoundControls } from '@desktop/pages/viewer/useSound'

describe('browser-only panels', () => {
  it('offers only text in the empty clipboard', async () => {
    render(<ClipboardPanel pc="Office" shared there get={() => Promise.resolve(null)} share={() => {}} nth={0} textOnly />)
    expect(await screen.findByText('Copy text on one PC and paste it on the other one.')).toBeInTheDocument()
    expect(screen.queryByText(/Copy something on one PC/)).not.toBeInTheDocument()
  })

  it('keeps speakers but hides the microphone and its old-version notice', () => {
    const sound: SoundControls = {
      browser: true, checks: false, hears: false, cable: false, cabling: null, setUp: () => {}, there: null,
      here: { speaker: [], microphone: [] }, chosen: { speaker: '', microphone: '' }, choose: () => {}, level: () => 0,
      talks: false, talk: () => {}, problem: null, chime: () => {}, watch: () => {},
    }
    render(<SoundPanel pc="Office" look={{ quality: 'auto', sound: true }} onLook={() => {}} sound={sound} silences={false} />)
    expect(screen.getByText('Speakers here')).toBeInTheDocument()
    expect(screen.queryByText('Microphone here')).not.toBeInTheDocument()
    expect(screen.queryByText(/is older\. Update it/)).not.toBeInTheDocument()
  })
})
