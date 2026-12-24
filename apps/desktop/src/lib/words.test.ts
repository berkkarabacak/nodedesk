import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import type { Account, Device, Link, Problem, Why } from './remote'
import { lastUsed, news, nobody, removing, signingIn, whereabouts, type Notice } from './words'

/** The table of sentences in the contract, as this PC says them. */
const agreed = new Map(
  [...readFileSync('../../docs/one-app.md', 'utf8').matchAll(/^\| (.+?) \| (.+) \|$/gm)].map(([, when, sentence]) => [
    when.replaceAll('`', ''),
    sentence.replace(/^PC: (.+?) Phone: .+$/, '$1').replace(/([Tt])his phone/, '$1his PC').replaceAll('{pc}', 'Office').replaceAll('{name}', 'My phone'),
  ]),
)
const connected: Link = { state: 'connected' }
/** A title has no full stop. */
const whole = ([title, text]: Notice) => `${title}${title.endsWith('?') ? '' : '.'} ${text}`

describe('What the window says about the account', () => {
  const out = (problem: Problem | null): Account => ({ state: 'out', email: null, problem })

  it('uses the sentences of docs/one-app.md for every way that signing in can end', () => {
    const problems: Problem[] = ['noInternet', 'cancelled', 'ended', 'removed', 'unavailable', 'full', 'failed']
    for (const problem of problems) {
      const sentence = agreed.get('problem: ' + problem)
      expect(sentence, problem).toMatch(/\.$/)
      expect(whole(signingIn(out(problem))).startsWith(sentence!), problem).toBe(true)
    }
    expect(signingIn(out(null))[1]).toBe(agreed.get('signed out'))
    expect(whole(signingIn({ ...out(null), state: 'opening' }))).toBe(agreed.get('opening, PC'))
  })

  it('has forgotten the last problem while the browser is open', () => {
    expect(signingIn({ ...out('failed'), state: 'opening' })[0]).toBe('Continue in your browser')
  })

  it('has an answer for a problem that a newer version may know', () => {
    expect(signingIn(out('somethingNew' as Problem))[0]).toBe('Signing in did not work')
  })
})

describe('What the window says about the other devices', () => {
  const pc: Device = { id: 'office', name: 'Office', platform: 'windows', used: Date.now() / 1000, here: null }

  it('uses the sentences of docs/one-app.md', () => {
    for (const here of ['yes', 'off', 'no'] as const) expect(whereabouts({ ...pc, here }, false), here).toBe(agreed.get('here: ' + here))
    expect(whole(nobody)).toBe(agreed.get('no other device'))
    expect(whole(removing('My phone'))).toBe(agreed.get('before removing'))
  })

  it('says when a device was used while it cannot know more', () => {
    expect(whereabouts(pc, false)).toBe('Used today')
    expect(whereabouts({ ...pc, here: 'no' }, true)).toBe('Connected now')
  })
})

describe('What the window says about a connection', () => {
  it('uses the sentences of docs/one-app.md', () => {
    const reasons: Why[] = ['unreachable', 'noInternet', 'removed', 'oldVersion', 'off', 'replaced', 'endedThere']
    for (const why of reasons) expect(news({ state: 'ended', why }, 'shown', true, 'Office'), why).toBe(agreed.get('ended: ' + why))
    expect(news({ state: 'connecting' }, 'shown', false, 'Office')).toBe(agreed.get('connecting'))
    expect(news({ state: 'reconnecting' }, 'shown', true, 'Office')).toBe(agreed.get('reconnecting'))
    expect(news(connected, 'locked', true, 'Office')).toBe(agreed.get('screen: locked'))
    expect(news(connected, 'off', true, 'Office')).toBe(agreed.get('screen: off'))
  })

  it('says nothing while there is a picture or after the person left', () => {
    expect(news(connected, 'shown', true, 'Office')).toBeNull()
    expect(news({ state: 'ended', why: 'closed' }, 'shown', true, 'Office')).toBeNull()
  })

  it('stays with "connecting" until there is something to see', () => {
    expect(news(connected, 'shown', false, 'Office')).toBe('Connecting to Office…')
  })

  it('has an answer for a reason that a newer version may know', () => {
    expect(news({ state: 'ended', why: 'somethingNew' as Why }, 'shown', false, 'Office')).toMatch(/does not answer/)
  })
})

describe('Times', () => {
  const now = new Date(2026, 11, 23, 8, 0).getTime()
  const at = (...date: [number, number, number, number]) => new Date(...date).getTime() / 1000

  it('counts days as people do, from midnight to midnight', () => {
    expect(lastUsed(null, now)).toBe('Not used yet')
    expect(lastUsed(at(2026, 11, 23, 0), now)).toBe('Used today')
    expect(lastUsed(at(2026, 11, 22, 23), now)).toBe('Used yesterday')
    expect(lastUsed(at(2026, 11, 13, 23), now)).toBe('Used 10 days ago')
    expect(lastUsed(at(2026, 8, 3, 12), now)).toMatch(/^Used on 3 Sept? 2026$/)
  })

  it('does not mind a clock that is wrong', () => {
    expect(lastUsed(at(2027, 0, 5, 12), now)).toBe('Used today')
  })
})
