import { fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { Monitor, Pencil, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { expect, test, vi } from 'vitest'
// @ts-expect-error It is plain JavaScript without types.
import colours from '../../tailwind.config.js'
import { Fold, Group, Row, Way } from './Group'
import { useMenu } from './Menu'
import { Button, Dialog, Halves, Icon, Page, Question, Status, Switch } from './parts'

const button = (name: string) => screen.getByRole('button', { name })

test('a button does what it is for', async () => {
  const press = vi.fn()
  render(<Button onClick={press}>Connect</Button>)
  await userEvent.click(button('Connect'))
  expect(press).toHaveBeenCalledOnce()
})

test('a busy button does nothing and keeps the focus', async () => {
  const press = vi.fn(), submit = vi.fn(event => event.preventDefault())
  render(<form onSubmit={submit}><Button busy type="submit" onClick={press}>Saving…</Button></form>)
  await userEvent.click(button('Saving…'))
  expect(button('Saving…')).toHaveFocus()
  expect(button('Saving…')).toHaveAttribute('aria-disabled', 'true')
  expect(press).not.toHaveBeenCalled()
  expect(submit).not.toHaveBeenCalled()
})

test('a button that is off says why, and does nothing else', async () => {
  const press = vi.fn(), tell = vi.fn(), why = 'Laptop is not there at the moment.'
  render(<Button off={why} onOff={tell} onClick={press}>Send files</Button>)
  await userEvent.tab()
  expect(button('Send files')).toHaveFocus()
  expect(button('Send files')).toHaveAttribute('title', why)
  expect(button('Send files')).toHaveAttribute('aria-description', why)
  await userEvent.keyboard('{Enter}')
  expect(tell).toHaveBeenCalledExactlyOnceWith(why)
  expect(press).not.toHaveBeenCalled()
})

test('a symbol has a name, and off it says why', () => {
  const { rerender } = render(<Icon icon={Pencil} label="Rename" />)
  expect(button('Rename')).toHaveAttribute('title', 'Rename')
  rerender(<Icon icon={Pencil} label="Rename" off="Not now." />)
  expect(button('Rename')).toHaveAttribute('title', 'Not now.')
})

test('a click on the words of a switch counts', async () => {
  const change = vi.fn()
  render(<Switch label="Start with Windows" hint="It waits next to the clock." on={false} onChange={change} />)
  expect(screen.getByRole('switch', { name: 'Start with Windows' })).toHaveAccessibleDescription('It waits next to the clock.')
  await userEvent.click(screen.getByText('It waits next to the clock.'))
  expect(change).toHaveBeenCalledExactlyOnceWith(true)
})

test('the status is there in words, not only as a dot', () => {
  const { container } = render(<Status light="on">Online</Status>)
  expect(screen.getByText('Online')).toBeVisible()
  expect(container.querySelector('[data-light="on"]')).toHaveAttribute('aria-hidden', 'true')
})

test('arrows choose another answer, and Tab goes to the chosen one', async () => {
  const change = vi.fn()
  function Fingers() {
    const [value, setValue] = useState<'touch' | 'pad'>('touch')
    return <Halves label="Fingers" options={[['touch', 'Touch'], ['pad', 'Touchpad']]} value={value} onChange={next => { change(next); setValue(next) }} />
  }
  render(<Fingers />)
  const user = userEvent.setup()
  const answer = (name: string) => screen.getByRole('radio', { name })
  await user.tab()
  expect(answer('Touch')).toHaveFocus()
  await user.keyboard('{ArrowRight}')
  expect(answer('Touchpad')).toHaveFocus()
  expect(answer('Touchpad')).toBeChecked()
  await user.keyboard('{ArrowRight}')
  expect(answer('Touch')).toBeChecked()
  await user.click(answer('Touch'))
  expect(change.mock.calls).toEqual([['pad'], ['touch']])
})

test('a group opens and closes', async () => {
  render(<Fold icon={Monitor} title="This PC" text="Your devices can connect"><Row title="Start with Windows" /></Fold>)
  const title = screen.getByRole('button', { name: /^This PC/ })
  expect(title).toHaveAttribute('aria-expanded', 'false')
  expect(screen.queryByText('Start with Windows')).toBeNull()
  await userEvent.click(title)
  expect(title).toHaveAttribute('aria-expanded', 'true')
  expect(screen.getByText('Start with Windows')).toBeVisible()
  // The rows say it now.
  expect(screen.queryByText('Your devices can connect')).toBeNull()
  await userEvent.click(title)
  expect(screen.queryByText('Start with Windows')).toBeNull()
})

test('rows are a list if somebody should know how many there are, and a way leads somewhere', async () => {
  const go = vi.fn()
  render(<><Group list><li>One</li><li>Two</li></Group><Group><Way title="Licences" onClick={go} /></Group></>)
  expect(screen.getAllByRole('listitem')).toHaveLength(2)
  await userEvent.click(button('Licences'))
  expect(go).toHaveBeenCalledOnce()
})

const rename = vi.fn(), below = vi.fn()

function Card() {
  const [asked, setAsked] = useState(false)
  const { menu, opener, onContextMenu } = useMenu('Laptop', [
    { icon: Pencil, label: 'Rename', onSelect: rename },
    { icon: Trash2, label: 'Remove', bad: true, onSelect: () => setAsked(true) },
  ])
  return (
    <div onKeyDown={below}>
      <div onContextMenu={onContextMenu}><p>Laptop</p><Button {...opener}>More</Button>{menu}</div>
      <Button>Beside</Button>
      {asked && <Question title="Remove Laptop?" text="It is signed out there." no="Keep" yes="Remove" doing="Removing…" action={async () => {}} onClose={() => setAsked(false)} />}
    </div>
  )
}
const line = (name: string) => screen.getByRole('menuitem', { name })
const noMenu = () => expect(screen.queryByRole('menu')).toBeNull()

test('the menu works with the keyboard and gives the focus back', async () => {
  render(<Card />)
  const user = userEvent.setup()
  await user.tab()
  await user.keyboard('{Enter}')
  expect(button('More')).toHaveAttribute('aria-expanded', 'true')
  expect(line('Rename')).toHaveFocus()
  below.mockClear()
  await user.keyboard('{ArrowDown}')
  expect(line('Remove')).toHaveFocus()
  await user.keyboard('{ArrowDown}')
  expect(line('Rename')).toHaveFocus()
  await user.keyboard('{ArrowUp}')
  expect(line('Remove')).toHaveFocus()
  await user.keyboard('{Home}')
  expect(line('Rename')).toHaveFocus()
  await user.keyboard('{End}')
  expect(line('Remove')).toHaveFocus()
  await user.keyboard('{Escape}')
  noMenu()
  expect(button('More')).toHaveFocus()
  // The page behind it hears nothing of that.
  expect(below).not.toHaveBeenCalled()
})

test('a line of the menu is done once, and the menu is gone', async () => {
  rename.mockClear()
  render(<Card />)
  await userEvent.click(button('More'))
  await userEvent.click(line('Rename'))
  expect(rename).toHaveBeenCalledOnce()
  noMenu()
  expect(button('More')).toHaveFocus()
})

test('a question comes after the menu', async () => {
  render(<Card />)
  await userEvent.click(button('More'))
  await userEvent.click(line('Remove'))
  noMenu()
  expect(screen.getByRole('dialog', { name: 'Remove Laptop?' })).toBeVisible()
})

test('a press beside the menu or on its button closes it', async () => {
  render(<Card />)
  const user = userEvent.setup()
  await user.click(button('More'))
  await user.click(button('More'))
  noMenu()
  await user.click(button('More'))
  await user.click(button('Beside'))
  noMenu()
  expect(button('Beside')).toHaveFocus()
})

test('a right-click opens the menu at the pointer, the menu key below its button', () => {
  render(<Card />)
  fireEvent.contextMenu(screen.getByText('Laptop'), { button: 2, clientX: 40, clientY: 50 })
  expect(screen.getByRole('menu', { name: 'Laptop' })).toHaveStyle({ left: '40px', top: '50px' })
  fireEvent.contextMenu(screen.getByText('Laptop'), { button: 0 })
  expect(screen.getByRole('menu', { name: 'Laptop' })).toHaveStyle({ left: '8px', top: '8px' })
})

test('Escape goes back from a page, but not out of a field or a question', async () => {
  const back = vi.fn()
  const page = (more: boolean) => <Page title="Settings" onBack={back}><input aria-label="Name" />{more && <Dialog title="Sure?" onClose={() => {}}>Yes</Dialog>}</Page>
  const { rerender } = render(page(true))
  expect(screen.getByRole('heading', { name: 'Settings' })).toHaveFocus()
  const user = userEvent.setup()
  await user.keyboard('{Escape}')
  rerender(page(false))
  await user.click(screen.getByRole('textbox'))
  await user.keyboard('{Escape}')
  expect(back).not.toHaveBeenCalled()
  await user.click(screen.getByRole('heading'))
  await user.keyboard('{Escape}')
  expect(back).toHaveBeenCalledOnce()
  await user.click(button('Back'))
  expect(back).toHaveBeenCalledTimes(2)
})

/** As WCAG 2 computes it. */
function contrast(one: string, other: string) {
  const light = (colour: string) => [0.2126, 0.7152, 0.0722].reduce((sum, part, n) => {
    const v = parseInt(colour.slice(1 + 2 * n, 3 + 2 * n), 16) / 255
    return sum + part * (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
  }, 0)
  const [dark, bright] = [light(one), light(other)].sort((a, b) => a - b)
  return (bright + 0.05) / (dark + 0.05)
}

test('everything can be read', () => {
  const { ground, low, card, high, top, edge, off, ink, soft, quiet, accent, warn, fail } = colours.theme.extend.colors
  const texts: [string, string][] = [
    ...[ground, low, card, high].flatMap(behind => [ink, soft, quiet, accent.DEFAULT, warn.DEFAULT, fail.DEFAULT].map((text): [string, string] => [text, behind])),
    [ink, top], [soft, top], [accent.ink, accent.DEFAULT], [accent.ink, accent.soft], [accent.DEFAULT, accent.deep], [accent.soft, accent.deep],
    [warn.DEFAULT, warn.deep], [fail.DEFAULT, fail.deep], [ground, fail.DEFAULT],
  ]
  for (const [text, behind] of texts) expect(contrast(text, behind), `${text} on ${behind}`).toBeGreaterThanOrEqual(4.5)
  for (const [shape, behind] of [[edge, low], [edge, high], [off, card], [off, low], [ground, off]])
    expect(contrast(shape, behind), `${shape} on ${behind}`).toBeGreaterThanOrEqual(3)
})
