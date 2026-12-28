import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import type { Account, Device, Files, HelperLine, HelperState, Link, Problem, Trouble, Why } from './remote'
import {
  ago, amount, asks, helping, lastUsed, news, nobody, offered, progress, refused, removing, signingIn, whereabouts, type Notice,
} from './words'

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
  const now = new Date(2026, 11, 23, 8, 0).getTime()
  const pc: Device = { id: 'office', name: 'Office', platform: 'windows', used: now / 1000, here: null, last: null, seen: null }

  it('uses the sentences of docs/one-app.md', () => {
    for (const here of ['yes', 'off', 'no'] as const) expect(whereabouts({ ...pc, here }, false), here).toBe(agreed.get('here: ' + here))
    expect(whole(nobody)).toBe(agreed.get('no other device'))
    expect(whole(removing('My phone'))).toBe(agreed.get('before removing'))
  })

  it('says how long ago a PC was there, and never as if it were now', () => {
    const seen = now / 1000 - 300
    const said = (when: string) => agreed.get(when)?.replace('{time}', '5 minutes ago')
    expect(whereabouts({ ...pc, here: 'no', seen }, false, false, now)).toBe(said('here: no, seen before'))
    for (const here of ['yes', 'off', 'no'] as const) {
      expect(whereabouts({ ...pc, last: { here, at: seen }, seen }, false, false, now), here).toBe(said('here: null, seen before'))
    }
    expect(whereabouts(pc, false, false, now)).toBe(agreed.get('here: null, never seen'))
  })

  it('says when a device was used while it cannot know more', () => {
    expect(whereabouts(pc, false, true, now)).toBe('Used today')
    expect(whereabouts({ ...pc, platform: 'android' }, false, false, now)).toBe('Used today')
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
    expect(refused()).toBe(agreed.get('admin'))
    expect(refused(true)).toBe(agreed.get('admin: all'))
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

describe('What the window says about the helper', () => {
  it('uses the sentences of docs/one-app.md', () => {
    const states: HelperState[] = ['off', 'ready', 'working', 'paused']
    for (const state of states) expect(helping(state, 'Office'), state).toBe(agreed.get('helper: ' + state))
  })

  it('notices a question that nobody has answered', () => {
    const lines = (...said: [HelperLine['who'], string][]) => asks(said.map(([who, text]) => ({ who, text })))
    expect(lines()).toBe(false)
    expect(lines(['person', 'Shall we begin?'])).toBe(false)
    expect(lines(['person', 'Send it'], ['helper', 'Shall I send it to Ada?\n'], ['step', 'This cost about 2 US cents.'])).toBe(true)
    expect(lines(['helper', 'Shall I send it?'], ['person', 'No'], ['step', 'Clicks'])).toBe(false)
    expect(lines(['helper', 'Did it work? Yes, it did.'])).toBe(false)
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

  it('says how long ago something was', () => {
    const before = (minutes: number) => ago(now / 1000 - minutes * 60, now)
    expect([0.9, 1, 59.9, 60, 7 * 60].map(before)).toEqual(['just now', 'a minute ago', '59 minutes ago', 'an hour ago', '7 hours ago'])
    expect([8 * 60 + 1, 32 * 60].map(before)).toEqual(['yesterday', 'yesterday'])
    expect([ago(at(2026, 8, 3, 12), now), ago(at(2025, 11, 31, 12), now)]).toEqual(['on 3 September', 'on 31 December 2025'])
  })

  it('does not mind a clock that is wrong', () => {
    expect(ago(at(2027, 0, 5, 12), now)).toBe('just now')
    expect(lastUsed(at(2027, 0, 5, 12), now)).toBe('Used today')
  })
})

describe('What the window says about files', () => {
  const files = (more: Partial<Files>) => ({ job: 'send', state: 'moving', name: 'My phone', nth: 1, count: 1, bytes: 0, size: 9, ...more }) as Files

  it('uses the sentences of docs/one-app.md', () => {
    const [send, save] = (['send', 'save'] as const).map(job => (more: Partial<Files> = {}) => progress(files({ job, ...more }), 'Office'))
    expect(agreed.get('files: moving')).toBe(`${send()} or ${save()} For several: ${send({ nth: 2, count: 3 }).replace('2', '{nth}').replace('3', '{count}')}`)
    expect(agreed.get('files: done')).toContain(`${send({ state: 'done' })} or ${save({ state: 'done' })} For several`)
    for (const why of ['full', 'gone', 'changed', 'lost', 'failed'] as Trouble[]) {
      const failed = { state: 'failed', why } as Partial<Files>
      const sentences = [...new Set([send(failed), save(failed)])]
      expect(sentences.join(' or '), why).toBe(agreed.get('files: ' + why))
    }
    expect(save({ state: 'done', count: 3 })).toBe('3 files are in your Downloads folder.')
    expect(offered({ offer: 1, files: [], folders: true })).toEqual([null, agreed.get('a folder in it')])
    const many = Array.from({ length: 500 }, () => ({ name: 'a', size: 2 }))
    expect(offered({ offer: 1, files: many, more: true })).toEqual(['500 files, 1 KB', agreed.get('more than 500')])
    expect(offered({ offer: 1, files: [{ name: 'report.pdf', size: 2_000_000 }] })).toEqual(['report.pdf, 2 MB', null])
  })

  it('says how much it is in few digits', () => {
    const sizes = [0, 1, 999, 1000, 9_940, 9_960, 999_400, 999_600, 1_449_999, 12_345_678, 5e9, 4.2e15].map(amount)
    expect(sizes).toEqual(['0 bytes', '1 byte', '999 bytes', '1 KB', '9.9 KB', '10 KB', '999 KB', '1 MB', '1.4 MB', '12 MB', '5 GB', '4200 TB'])
  })
})
