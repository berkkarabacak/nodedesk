import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { job, past, usual } from '../dev/pretend'
import type { Account, Device, Files, HelperLine, HelperState, Link, PostJob, PostPast, PostWhy, Problem, Trouble, Why } from './remote'
import {
  ADD_PC, ALL_DEVICES, COMPUTERS, GET, APPEARS, BESIDE, DROP, EXIT, FIND, HERE, HOME, KEYS, LAND, LID, LOOKING, LOOKS, MENU, MICROPHONE_DEFAULT, MORE_PCS, NEWEST, NO_MORE_PCS, NO_VISITS, NONE, OLD_SOUND, PICTURES, RECEIVED, SAVE_IN, SAVE_PICTURE, SHARE, SIZES, SPEEDS, STAYS_HERE,
  TELL, UPDATES, WHICH,
  ago, amount, apart, asks, boards, copied, dark, finished, first, grey, helping, initials, lastUsed, letGo, lit, more, news, next, nobody, offered, openFolder, others, pictureSaved, progress, quitting,
  reachable, received, refused, removing, road, second, sending, sides, signingIn, silent, sounds, standing, there, timeLeft, told, underway, unheard, visited, whereabouts, type Notice,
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
    const problems: Problem[] = ['noInternet', 'cancelled', 'ended', 'removed', 'unavailable', 'full', 'leaving', 'failed']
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
    expect(news({ state: 'connecting' }, 'shown', false, 'Office', true)).toBe(agreed.get('waking'))
    expect(news({ state: 'ended', why: 'unreachable' }, 'shown', false, 'Office', true)).toBe(agreed.get('ended: unreachable, after waking'))
    expect(news({ state: 'ended', why: 'off' }, 'shown', false, 'Office', true)).toBe(agreed.get('ended: off'))
    expect(whole(dark('Office'))).toBe(agreed.get('dark: the switch'))
    expect(lit('Office', true)).toBe(agreed.get('dark: not any more'))
    expect(lit('Office', false)).toBe(agreed.get('dark: not possible'))
    expect(news({ state: 'reconnecting' }, 'shown', true, 'Office')).toBe(agreed.get('reconnecting'))
    expect(news(connected, 'locked', true, 'Office')).toBe(agreed.get('screen: locked'))
    expect(news(connected, 'off', true, 'Office')).toBe(agreed.get('screen: off'))
    expect(refused()).toBe(agreed.get('admin'))
    expect(refused(true)).toBe(agreed.get('admin: all'))
    expect(apart('Office')).toBe(agreed.get('share: off'))
    expect(whole(SHARE)).toBe(agreed.get('the shared clipboard, in the settings'))
    expect(OLD_SOUND('Office')).toBe(agreed.get('sound: older PC, PC'))
    expect(whole(MICROPHONE_DEFAULT)).toBe(agreed.get('microphone: PCs opened, PC'))
    expect(sounds('Office').deaf).toBe(agreed.get('sound: no virtual microphone, PC'))
    expect(sounds('Office').possible).toBe(agreed.get('cable: possible, PC'))
    for (const state of ['working', 'restart', 'refused', 'failed'] as const) expect(sounds('Office').cabling[state], state).toBe(agreed.get(`cable: ${state}, PC`))
    expect(sounds('Office').mine).toBe(agreed.get('sound: the microphone is on, PC'))
    expect(unheard('Office')).toBe(agreed.get('sound: the microphone went off, PC'))
    expect(sounds('Office').problems.refused).toBe(agreed.get('sound: not allowed, PC'))
    expect(HOME).toBe(agreed.get('tabs: the start page'))
    expect(MORE_PCS).toBe(agreed.get('tabs: the plus'))
    expect(LOOKING).toBe(agreed.get('tabs: the plus, looking'))
    expect(NO_MORE_PCS).toBe(agreed.get('tabs: the plus, nobody'))
    expect(ALL_DEVICES).toBe(agreed.get('tabs: the plus, the start page'))
    expect(whole([boards('Office', true).none, boards('Office', true).kinds])).toBe(agreed.get('clipboard: nothing yet, PC'))
    expect(boards('Office', true).long).toBe(agreed.get('clipboard: too long, PC'))
    expect(boards('Office', true).kept).toBe(agreed.get('clipboard: private, PC'))
    for (const speed of ['slow', 'verySlow'] as const) expect(SPEEDS[speed], speed).toBe(agreed.get('speed: ' + speed))
    for (const way of ['direct', 'other', 'vpnHere', 'vpnThere'] as const) expect(road(way, 'Office'), way).toBe(agreed.get('way: ' + way))
    expect(whole(silent('Office'))).toBe(agreed.get('silent: the switch'))
    expect(NO_VISITS).toBe(agreed.get('visits: nobody yet'))
    expect([sides.button('Office'), sides.top, sides.empty, sides.more, sides.closed])
      .toEqual(['the button', 'line at the top', 'nothing in it', 'more', 'this PC is closed'].map(when => agreed.get('sides: ' + when)))
    expect(whole(GET)).toBe(agreed.get('marked: the button'))
    expect(sides.top).toMatch(/Nothing gets deleted/)
    expect(STAYS_HERE).toBe(agreed.get('visits: the list'))
    expect(SAVE_PICTURE).toBe(agreed.get('more: the button for a picture'))
    expect([UPDATES, LOOKS, NEWEST]).toEqual(['before somebody asks', 'looking', 'nothing newer'].map(when => agreed.get('update: ' + when)))
    expect(pictureSaved('{name}')).toBe(agreed.get('more: a picture was saved')?.replace('My phone', '{name}'))
    for (const [, name] of SIZES) expect(agreed.get('more: size'), name).toContain(name)
    expect(KEYS.map(([name]) => name).join(', ')).toBe(agreed.get('more: keys'))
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

  it('say when a device was here, and for how long', () => {
    const now = new Date(2027, 0, 5, 12).getTime()
    const at = (day: number, hour: number, minute = 0) => new Date(2027, 0, day, hour, minute).getTime() / 1000
    const said = (from: number, until: number | null = null, here = false) => visited({ id: 'a', name: 'A', from, until, here }, now)
    expect(said(at(5, 9, 5), null, true)).toBe('Connected now, since 09:05')
    expect(said(at(4, 9, 5), null, true)).toBe('Connected now, since yesterday, 09:05')
    expect(said(at(5, 9), at(5, 9) + 59)).toBe('Today, 09:00, for less than a minute')
    expect(said(at(5, 9), at(5, 9, 1))).toBe('Today, 09:00, for a minute')
    expect(said(at(4, 9), at(4, 9, 45))).toBe('Yesterday, 09:00, for 45 minutes')
    expect(said(at(2, 9), at(2, 10, 10))).toBe('2 January, 09:00, for an hour')
    expect(said(at(-10, 9))).toBe('21 December 2026, 09:00')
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

  it('says where files are and how to send them in the words of docs/one-app.md', () => {
    expect(agreed.get('the first picture of a PC that takes files, once, PC')).toBe(DROP)
    expect(agreed.get('where received files are, PC')).toContain(RECEIVED)
  })

  it('says how much it is in few digits', () => {
    const sizes = [0, 1, 999, 1000, 9_940, 9_960, 999_400, 999_600, 1_449_999, 12_345_678, 5e9, 4.2e15].map(amount)
    expect(sizes).toEqual(['0 bytes', '1 byte', '999 bytes', '1 KB', '9.9 KB', '10 KB', '999 KB', '1 MB', '1.4 MB', '12 MB', '5 GB', '4200 TB'])
  })
})

/** A sentence of the tables for the second door and the new look, with everything filled in. */
function agreedOn(key: string, filled: Record<string, string | number> = {}): string {
  const sentence = agreed.get(key)
  expect(sentence, key).toBeDefined()
  return Object.entries({ device: 'Office', ...filled }).reduce((text, [name, value]) => text.replaceAll(`{${name}}`, `${value}`), sentence!)
}
const office = { id: 'office', name: 'Office' }

describe('What the window says about files without an open screen', () => {
  const now = new Date(2026, 11, 23, 8, 0).getTime()
  const time = '5 minutes ago'
  const moves = (more: Partial<PostJob> = {}) => job({ with: office, ...more })
  const over = (more: Partial<PostPast> = {}) => past({ with: office, at: now / 1000 - 300, ...more })
  const one = { name: 'My phone', files: 1 }

  it('uses the sentences of docs/one-app.md on the way', () => {
    const [title, much] = underway(moves())
    expect(`${title} or ${underway(moves({ out: false }))[0]}`)
      .toBe(agreedOn('post: moving, several', { nth: 3, count: 12, time: '2 minutes left' }))
    expect(`${underway(moves(one))[0]} or ${underway(moves({ ...one, out: false }))[0]}`)
      .toBe(agreedOn('post: moving', { what: 'My phone', time: '2 minutes left' }))
    expect(much).toBe(agreedOn('post: how much', { bytes: '700 MB', size: '2 GB' }))
    expect(underway(moves({ direct: false }), moves())[1]).toBe(agreedOn('post: no direct way'))
    const behind = moves({ state: 'waiting', files: 2 })
    const then = agreedOn('post: waiting, another one is before it', { what: '2 files' })
    expect([next(behind), underway(moves(), behind)[1], underway(behind)[0]]).toEqual([then, then, then])
    for (const state of ['looking', 'checking'] as const) expect(underway(moves({ state }))).toEqual(['12 files to Office', agreedOn('post: ' + state)])
    for (const why of ['away', 'noInternet', 'off', 'older', 'far'] as const) {
      expect(underway(moves({ state: 'waiting', why }))).toEqual(['12 files to Office', agreedOn('post: waiting, ' + why)])
    }
    for (const why of ['away', 'off', 'older'] as const) {
      expect(underway(moves({ state: 'waiting', why, with: { id: 'phone', name: 'Office', phone: true } }))[1]).toBe(agreedOn(`post: waiting, ${why}, for a phone`))
    }
  })

  it('uses the sentences of docs/one-app.md for a pause and while everything is read again', () => {
    expect(underway(moves({ state: 'waiting', why: 'paused', left: null }))).toEqual([agreedOn('post: paused', { what: '12 files' }).replace('{pc}', 'Office'), '700 MB of 2 GB'])
    const reads = (out: boolean) => underway(moves({ state: 'reading', out }))
    expect([reads(true)[0], reads(false)[0]]).toEqual(['12 files to Office, 2 minutes left', '12 files from Office, 2 minutes left'])
    expect(`${reads(true)[1]} or ${reads(false)[1]}`).toBe(agreedOn('post: reading'))
    const [same, some] = agreedOn('post: read again', { count: 9, files: 12 }).split(' If somebody moved some of them already: ')
    expect(finished(over({ same: 12 }))[1]).toBe(`They are in the Downloads folder there. ${same}`)
    expect(finished(over({ same: 9, out: false }))[1]).toBe(`They are in your Downloads folder. ${some}`)
    expect(told(over({ same: 12 }), undefined, now)).toBe(`${agreedOn('post: list, sent', { time })} · 2 GB · ${agreedOn('post: list, checked')}`)
    // Only if nothing is missing in it.
    expect(told(over({ same: 9 }), undefined, now)).toBe(`${agreedOn('post: list, sent', { time })} · 2 GB`)
    expect(finished(over({ same: 11, failed: 1 }))[1]).toBe('1 of 12 files were not sent.')
  })

  it('has something to say while numbers are missing', () => {
    expect(underway(moves({ nth: 0, bytes: 0, left: null }))).toEqual(['12 files to Office', '0 bytes of 2 GB'])
    expect(underway(moves({ state: 'looking', files: 0 }))[0]).toBe('Files to Office')
    expect(underway(moves({ state: 'waiting', files: 0, size: 0 }))).toEqual(['Next: files to Office', ''])
    expect(underway(moves({ files: 1, nth: 1, left: null }))[0]).toBe('1 file to Office')
  })

  it('says how long it still takes', () => {
    const times = [0, 59, 60, 119, 130, 3599, 3600, 7199, 7200, 86_399, 86_400].map(timeLeft)
    expect(times).toEqual([
      'less than a minute left', 'less than a minute left', 'a minute left', 'a minute left', '2 minutes left', '59 minutes left',
      'an hour left', 'an hour left', '2 hours left', '23 hours left', 'more than a day left',
    ])
    expect(new Set(times.map(text => text.replace(/\d+/, '{n}')))).toEqual(new Set(agreedOn('post: time').split(', ')))
  })

  it('uses the sentences of docs/one-app.md at the end', () => {
    expect(finished(over())).toEqual(['12 files to Office', agreedOn('post: sent, just now').split(' For one: ')[0]])
    expect(finished(over(one))[1]).toBe(agreedOn('post: sent, just now').split(' For one: ')[1])
    expect(finished(over({ out: false }))).toEqual(['12 files from Office', agreedOn('post: received, just now').split(' For one: ')[0]])
    expect(finished(over({ ...one, out: false }))[1]).toBe(agreedOn('post: received, just now').split(' For one: ')[1])
    expect(`${finished(over())[0]} or ${finished(over({ out: false }))[0]}`).toBe(agreedOn('post: list', { what: '12 files' }))
    expect(finished(over({ state: 'failed', why: 'full' }))[0]).toBe(agreedOn('post: did not get there', { what: '12 files' }))
    expect(finished(over({ state: 'failed', why: 'full', out: false }))[0]).toBe('12 files from Office')
    expect(told(over(), undefined, now)).toBe(agreedOn('post: list, sent', { time }) + ' · 2 GB')
    expect(told(over({ out: false }), undefined, now)).toBe(agreedOn('post: list, received', { time }) + ' · 2 GB')
    for (const [why, key] of [[null, 'post: list, cancelled'], ['cancelled', 'post: list, cancelled there']] as const) {
      const cancelled = over({ state: 'cancelled', why })
      expect([told(cancelled, undefined, now), finished(cancelled, undefined, now)[1]]).toEqual([agreedOn(key, { time }), agreedOn(key, { time })])
    }
  })

  it('says why something did not arrive', () => {
    const failed = (why: PostPast['why'], out = true) => told(over({ ...one, state: 'failed', why, out }))
    for (const why of ['full', 'failed'] as const) expect(`${failed(why)} or ${failed(why, false)}`).toBe(agreedOn('post: ' + why))
    for (const why of ['gone', 'changed', 'inUse', 'denied', 'long', 'many', 'folders', 'removed', 'late'] as const) {
      expect(failed(why), why).toBe(agreedOn('post: ' + why))
    }
    // From a newer version.
    expect(failed('somethingNew' as PostWhy)).toBe('My phone could not be sent.')
  })

  it('says what is missing when only some of it arrived', () => {
    const some = { failed: 2, first: { name: 'My phone', why: 'inUse' as const } }
    const [sent, came] = agreedOn('post: list, some failed', { count: 2, files: 12 }).replace(/ Then .+$/, '').split(' or ')
    expect(told(over(some))).toBe(`${sent} ${agreedOn('post: inUse')}`)
    expect(finished(over({ ...some, out: false }))[1]).toBe(`${came.replace(/\.?$/, '.')} ${agreedOn('post: inUse')}`)
    const [many, single] = agreedOn('post: links', { count: 3 }).split(' For one: ')
    expect(told(over({ left: 3 }), undefined, now)).toBe(`In Downloads on Office, ${time} · 2 GB. ${many}`)
    expect(finished(over({ left: 1 }))[1]).toBe(`They are in the Downloads folder there. ${single}`)
  })

  it('names the folder that somebody chose, but only for this PC', () => {
    expect(told(over({ out: false }), 'Pictures', now)).toBe(`In Pictures, ${time} · 2 GB`)
    expect(finished(over({ out: false }), 'Pictures')[1]).toBe('They are in your Pictures folder.')
    expect(told(over(), 'Pictures', now)).toBe(`In Downloads on Office, ${time} · 2 GB`)
    expect([received('Pictures'), openFolder('Pictures'), openFolder()]).toEqual(['Files you receive are in Pictures.', 'Open Pictures', 'Open Downloads'])
  })

  it('uses the sentences of docs/one-app.md for choosing and dropping', () => {
    expect(sending('Office')).toEqual([agreedOn('post: choose, the title'), agreedOn('post: choose, on the start page'), null])
    expect(sending('Office', true).slice(1)).toEqual([
      agreedOn('post: choose, beside the picture'), agreedOn('post: choose, how to get a file, beside the picture'),
    ])
    expect(sending('Office')[0]).toBe(agreedOn('post: held, over the window, on each PC'))
    expect(HERE).toBe(agreedOn('post: held, over a PC, on it'))
    expect(letGo('Office')).toBe(agreedOn('post: held, over a PC, or beside with one PC'))
    expect(BESIDE).toBe(agreedOn('post: held, beside, with several PCs'))
    expect(LAND).toBe(agreedOn('post: held, below it'))
    expect(more(2)).toBe(agreedOn('post: more than three', { count: 2 }))
    expect(WHICH).toBe(agreedOn('post: dropped, with several PCs'))
    expect(NONE).toBe(agreedOn('post: dropped, no PC is there'))
    expect(sending('My phone', false, true)[2]).toBe(agreedOn('post: choose, for a phone'))
    expect(RECEIVED).toBe(agreedOn('post: list, empty'))
    expect(quitting.join(' ')).toBe(agreedOn('post: quit'))
  })
})

describe('What a card says about a device', () => {
  const now = new Date(2026, 11, 23, 8, 0).getTime()
  const pc: Device = { ...office, platform: 'windows', used: now / 1000, here: 'yes', last: null, seen: null }
  const phone: Device = { ...pc, platform: 'android', here: null }
  const seen = now / 1000 - 300

  it('has a dot and words for every state', () => {
    expect(standing(pc)).toEqual(['on', 'Online'])
    expect(standing({ ...pc, here: null }, { asking: true })).toEqual(['asking', 'Checking…'])
    expect(standing({ ...pc, here: null, seen }, {}, now)).toEqual(['ring', 'Last online 5 minutes ago'])
    expect(standing({ ...pc, here: 'no', seen }, {}, now)).toEqual(['ring', 'Offline · last online 5 minutes ago'])
    expect(standing({ ...pc, here: 'off' })).toEqual(['warn', 'Connections are turned off there'])
    expect(standing(pc, { older: true })).toEqual(['on', agreedOn('look: an older one')])
    expect(standing({ ...pc, here: 'no' }, { connected: true })).toEqual(['on', agreedOn('look: this one is here')])
    expect(standing(pc, { added: true })).toEqual(['on', agreedOn('look: a new device')])
    expect(standing(phone, { asking: true }, now)).toEqual([undefined, 'Used today'])
    expect(standing(phone, { connected: true })).toEqual(['on', agreedOn('look: this one is here')])
  })

  it('says that files are on their way, and only while they move', () => {
    const says = (more: Partial<PostJob>) => standing(pc, { job: job(more) })[1]
    expect(`${says({})} or ${says({ out: false })}`).toBe(agreedOn('post: on the card of the PC', { nth: 3, count: 12 }))
    expect(says({ files: 1, nth: 1 })).toBe('Online · sending 1 file')
    expect(says({ state: 'waiting', why: 'away' })).toBe('Online')
  })

  it('believes files that move more than what was known before', () => {
    const moving = { job: job() }
    for (const here of ['no', null] as const) {
      const before = { ...pc, here, seen }
      expect(standing(before, { ...moving, asking: true, offline: true }, now)).toEqual(['on', 'Online · sending 3 of 12 files'])
      expect(grey(before, moving)).toBeNull()
      expect(grey(before, { ...moving, older: true })).toBe(agreedOn('post: grey, older'))
    }
    // Files that wait prove nothing, and whoever turned connections off said so.
    expect(standing({ ...pc, here: 'no', seen }, { job: job({ state: 'waiting', why: 'away' }) }, now)).toEqual(['ring', 'Offline · last online 5 minutes ago'])
    expect(standing({ ...pc, here: 'off' }, moving)[0]).toBe('warn')
    expect(standing(phone, moving, now)).toEqual(['on', 'Online · sending 3 of 12 files'])
    expect(standing(phone, {}, now)).toEqual([undefined, 'Used today'])
  })

  it('never says that a PC is offline while this one has no internet', () => {
    expect(standing({ ...pc, here: 'no', seen }, { offline: true }, now)).toEqual(['ring', 'Last online 5 minutes ago'])
    expect(grey({ ...pc, here: 'no' }, { offline: true })).toBeNull()
  })

  it('says why files cannot go there', () => {
    for (const here of ['no', 'off'] as const) expect(grey({ ...pc, here }, { older: true })).toBe(agreedOn('post: grey, ' + here))
    expect(grey(pc, { older: true })).toBe(agreedOn('post: grey, older'))
    expect(grey(phone)).toBeNull()
    expect([grey(pc), grey({ ...pc, here: null })]).toEqual([null, null])
  })
})

describe('The letters of an account', () => {
  it('come from its address', () => {
    expect(['ann@example.com', 'ann.lee@example.com', 'ann_b-c@example.com', '7days@example.com', null].map(initials)).toEqual(['A', 'AL', 'AB', '7', ''])
  })
})

describe('The words of the new look', () => {
  const pc = usual.devices[0], phone = usual.devices[1]
  it('are those of docs/one-app.md', () => {
    expect([COMPUTERS, ADD_PC]).toEqual([agreedOn('start: title'), agreedOn('start: the plus')])
    expect([there(2, false), there(0, true), there(0, false)]).toEqual([agreedOn('start: how many are there').replace('{count}', '2'), agreedOn('start: not known yet'), agreedOn('start: none is there')])
    expect([others([pc]), others([pc, phone])]).toEqual([agreedOn('start: the row with the others'), agreedOn('start: the same, with a phone in it')])
    expect(FIND).toBe(agreedOn('look: many devices'))
    expect(EXIT).toBe(agreedOn('look: full screen'))
    expect(copied('Office')).toBe(agreedOn('look: an offer of files'))
    expect(first[0][1]).toBe(agreedOn('look: first step'))
    expect(whole(first[1])).toBe(agreedOn('look: second step'))
    const [install, sign] = second('ann@example.com')
    expect(`${install[0]}. ${sign[0]}. ${APPEARS}`).toBe(agreedOn('look: no other device'))
    expect(SAVE_IN).toBe(agreedOn('look: folder, setting'))
    expect(whole(TELL)).toBe(agreedOn('look: message, setting'))
    expect(whole(MENU)).toBe(agreedOn('right-click: setting'))
    expect(whole(LID)).toBe(agreedOn('look: lid, setting'))
    expect(PICTURES.map(([, name]) => name).join(', ').replace(/, (\w+)$/, ' or $1')).toBe(agreedOn('look: picture, setting'))
  })

  it('say whether this PC can be reached and who uses it', () => {
    const pc = { ...usual, name: 'Office' }
    expect(reachable(pc)).toEqual(['This PC', agreedOn('look: name of this PC'), 'Your devices can connect'])
    expect(reachable(pc, true)[2]).toBe(agreedOn('look: no internet'))
    expect(reachable({ ...pc, access: false }, true).slice(1)).toEqual([
      agreedOn('look: connections are off, below it'), agreedOn('look: connections are off'),
    ])
    expect(reachable({ ...pc, connected: ['phone'] })).toEqual([
      agreedOn('look: somebody is here', { device: 'My phone' }), 'It sees this screen and can use the pointer and the keyboard.', null,
    ])
    expect(reachable({ ...pc, connected: ['phone'], microphone: 'phone' })[0]).toBe('My phone is connected to this PC, its microphone is on')
    expect(reachable({ ...pc, connected: ['nobody knows'] })[0]).toBe('A device is connected to this PC')
  })

  it('say who uses this PC when it is more than one', () => {
    const pc = { ...usual, name: 'Office' }
    expect(reachable({ ...pc, connected: ['phone', 'office'] })).toEqual([
      agreedOn('look: two are here', { device: 'My phone', other: 'Office PC' }), agreedOn('look: two are here, below it'), null,
    ])
    expect(reachable({ ...pc, connected: ['phone', 'office', 'laptop'] }).slice(0, 2)).toEqual([
      agreedOn('look: more are here', { count: '3' }), 'My phone, Office PC and Travel laptop',
    ])
    expect(reachable({ ...pc, connected: ['phone', 'office', 'laptop'], microphone: 'phone' })[1]).toBe(
      agreedOn('look: one of them is heard', { device: 'My phone' }),
    )
  })
})
