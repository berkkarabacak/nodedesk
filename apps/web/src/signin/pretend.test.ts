import { describe, expect, it } from 'vitest'
import { pretendRead, pretendSignIn } from './pretend'

describe('development-only access', () => {
  it('has one pretended PC and a memory-only yes', async () => {
    expect(pretendSignIn().configured).toBe(true)
    expect((await pretendSignIn().yes()).token).toBe('development-only-token')
    expect(await pretendRead()).toEqual([{ id: 'a'.repeat(64), name: 'Pretended PC' }])
  })
})
