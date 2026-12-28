import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import Licences from './Licences'

describe('Licences', () => {
  it('are there without the marks of a web page', () => {
    render(<Licences onBack={() => {}} />)
    expect(screen.getByText(/GNU GENERAL PUBLIC LICENSE/)).toBeVisible()
    expect(document.querySelector('pre')?.textContent).not.toMatch(/\|---|^#|\]\(/m)
  })
})
