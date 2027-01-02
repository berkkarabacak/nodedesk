import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { useAttempt } from '../components/attempt'
import { useFocusKept } from '../components/focus'
import { Group, Row } from '../components/Group'
import { Button, card, field, Halves, Page, Question, Switch } from '../components/parts'
import { helper, PRIVACY, type Helper, type Maker } from '../lib/remote'

/**
 * `how` is what somebody has to know to get a key that works. `rented`: the person runs the AI on a computer that they
 * rent from this company, and the key has its address.
 */
const services: Record<Maker, { name: string; ai: string; keys: string; limit: string; how: string; rented?: string }> = {
  anthropic: {
    name: 'Anthropic', ai: 'Claude, an AI made by Anthropic,',
    keys: 'https://platform.claude.com/keys/api-keys', limit: 'https://platform.claude.com/spending/spend-limits',
    how: 'with an account that has some credit. Choose a workspace under “Scope”, then copy the key and paste it here.',
  },
  openai: {
    name: 'OpenAI', ai: 'GPT, an AI made by OpenAI,',
    keys: 'https://platform.openai.com/api-keys', limit: 'https://platform.openai.com/settings/organization/limits',
    how: 'with an account that has some credit, then copy the key and paste it here. A subscription to ChatGPT does not pay for this.',
  },
  google: {
    name: 'Google', ai: 'Gemini, an AI made by Google,',
    keys: 'https://aistudio.google.com/api-keys', limit: 'https://aistudio.google.com/spend',
    how: 'in a project with billing turned on, then copy the key and paste it here.',
  },
  skycua: {
    name: 'SkyCUA', ai: 'SkyCUA, an AI made by Accio that runs on a computer you rent,', rented: 'Modal',
    keys: 'https://github.com/berkkarabacak/nodedesk/blob/main/docs/skycua.md', limit: 'https://modal.com/settings/usage',
    how: 'once. At the end you get one line with the address and the key. Copy all of it and paste it here.',
  },
}

/** Estimates for 20 steps, from the prices of December 2026. */
const about: Record<string, string> = {
  'claude-opus-5-6': 'The most capable. A task with 20 steps costs about 65 US cents.',
  'claude-sonnet-5-6': 'Good for most tasks. The same task costs about 30 US cents.',
  'claude-haiku-5-5': 'For simple tasks. The same task costs about 2 US cents.',
  'gpt-6.2-sol': 'The most capable of these. A task with 20 steps costs about 30 US cents.',
  'gpt-6.1-terra': 'Good for most tasks. The same task costs about 15 US cents.',
  'gpt-6-luna': 'For simple tasks. The same task costs about 2 US cents.',
  'gemini-4-carbon': 'The dearest of these. A task with 20 steps costs about 65 US cents.',
  'gemini-4-neon': 'In the middle. The same task costs about 50 US cents.',
  'gemini-helium': 'The cheapest of these. The same task costs about 25 US cents.',
  'skycua-27b': 'Works quickly once it is on, and needs about five minutes to start. An hour costs about 4 US dollars, and nothing while it is off.',
}

const link = 'text-accent underline-offset-2 hover:underline'

/** Whoever presses Enter in the field for the key does not see what stands below the form. */
const show = (line: HTMLElement | null) => { line?.scrollIntoView?.({ block: 'nearest' }) }

/** Whether the devices may give orders to an AI on this PC, and what the person has to know before that. */
export default function HelperSettings({ onBack }: { onBack: () => void }) {
  const { problem, busy, attempt } = useAttempt()
  const [now, setNow] = useState<Helper | null>(null)
  /** The one that the page is about. Looking at another one changes nothing yet. */
  const [maker, setMaker] = useState<Maker>('anthropic')
  const [key, setKey] = useState('')
  const [chosen, setChosen] = useState('')
  const [news, setNews] = useState('')
  const [asked, setAsked] = useState(false)
  const kept = useFocusKept()

  const refresh = useCallback(async () => {
    const next = await helper.status()
    setNow(next)
    return next
  }, [])
  useEffect(() => {
    refresh().then(next => setMaker(working(next).id)).catch(() => {})
  }, [refresh])

  const { name, ai, keys, limit, how, rented } = services[maker]
  const offer = now?.makers.find(({ id }) => id === maker)
  const active = now && working(now)
  const here = active?.id === maker
  const on = here && now!.on
  const models = offer?.models ?? []
  const model = [chosen, now?.model].find(id => models.some(model => model.id === id)) ?? models[0]?.id ?? ''

  function turnTo(id: Maker) {
    setMaker(id)
    // A key for one company must not go to another one.
    setKey('')
    setNews('')
  }

  /** What is shown is what really holds, also after something went wrong. */
  const change = (action: () => Promise<void>) => attempt(() => action().finally(() => refresh()))

  async function start(event: FormEvent) {
    event.preventDefault()
    if (busy || !key.trim()) return
    if (!(await change(() => helper.start(key, model)))) return
    setKey('')
    setNews('The helper is on. Open this PC on your phone or on another PC and press the button AI helper there.')
  }

  return (
    <Page title="AI helper" onBack={onBack}>
      <div {...kept} className="space-y-6">
        <p className="max-w-[80ch] text-pretty text-soft">
          On your phone or another PC, say what you want done here, for example “Open the newest file in Downloads”.{' '}
          {ai} looks at the screen of this PC and uses its mouse and keyboard while you
          watch. It works only while one of your devices is connected.
        </p>
        <fieldset disabled={busy} className="min-w-0">
          <Group>
            <Row
              title="AI service" text={now?.on && !here && active && `At the moment the helper works with ${services[active.id].name}.`}
              end={now && <Halves small label="AI service" options={now.makers.map(({ id }) => [id, services[id].name] as const)} value={maker} onChange={turnTo} />}
            />
          </Group>
        </fieldset>
        <section aria-labelledby="risks">
          <h2 id="risks" className="mb-2 text-head font-semibold">{on ? 'Good to know' : 'Before you turn it on'}</h2>
          <ul className={`${card} list-disc space-y-2 py-4 pl-10 pr-5 text-soft marker:text-quiet`}>
            <li>
              It can make mistakes, and you are responsible for what it does here. You can stop it at any time on the
              device you are watching with, and it pauses as soon as you click or type there.
            </li>
            <li>
              {rented
                ? 'It never asks you by itself. So NodeDesk asks you before it presses most buttons, opens a file or sends something, and lets it type no passwords.'
                : 'It is told to ask you before it sends, buys, deletes or installs something, and never to type passwords.'}{' '}
              That is not certain, so close what it must not see or touch.
            </li>
            <li>Websites, mails and documents can contain text that is made to trick an AI.</li>
            <li>
              While it works, pictures of the whole screen and what you write to it go to{' '}
              {rented ? `the computer that you rent from ${rented}` : name}, and not at any other time. <a href={PRIVACY + '#helper'} target="_blank" rel="noreferrer" className={link}>What happens to them there</a>
            </li>
            <li>
              {rented
                ? `You rent the computer from ${rented}. It costs something as long as it is on, and turns itself off three minutes after the last step.`
                : `You use your own key and pay ${name} for it.`}{' '}
              NodeDesk earns nothing.{' '}
              <a href={limit} target="_blank" rel="noreferrer" className={link}>Set a monthly limit</a> there to avoid
              surprises.
            </li>
            {maker === 'google' && (
              <li>
                Without billing, people at Google may read what the helper sees and use it to improve products, so use a key
                from a project with billing. You must be 18 or older, and Google offers this for professional or business use.
              </li>
            )}
          </ul>
        </section>
        {offer && !offer.key && (
          <form onSubmit={start} className={`${card} space-y-5 p-5`}>
            <label className="block">
              <span className="font-semibold">{rented ? 'The address and key of your computer' : `Your key from ${name}`}</span>
              <input
                type="password" value={key} onChange={event => setKey(event.target.value)} autoComplete="off" spellCheck={false}
                // Without the button of the browser that shows the key. Other people may see this screen.
                aria-describedby="key" className={`${field} mt-2 [&::-ms-reveal]:hidden`}
              />
              <span id="key" className="mt-2 block text-pretty text-note text-quiet">
                <a href={keys} target="_blank" rel="noreferrer" className={link}>{rented ? 'Set up the computer' : 'Make a key'}</a> {how}{' '}
                Windows keeps it on this PC, and only {rented ?? name} gets to see it.
              </span>
            </label>
            <Models models={models} value={model} onChange={setChosen} />
            <Button look="main" type="submit" busy={busy} disabled={!key.trim()}>{busy ? 'Checking the key…' : 'Turn on the helper'}</Button>
          </form>
        )}
        {problem && <p ref={show} role="alert" className="scroll-my-6 text-pretty text-fail">{problem}</p>}
        <p role="status" className="text-pretty empty:hidden">{on ? news : ''}</p>
        {offer?.key && now && (
          <Group>
            <Switch
              label="Let my devices use the helper" hint={`When this is off, nothing goes to ${name}. The key stays here.`}
              on={on} onChange={on => change(() => helper.settings(on, here ? now.model : model))}
            />
            <div className="border border-transparent bg-card px-5 py-4">
              <Models
                models={models} value={here ? now.model : model}
                onChange={id => (here ? change(() => helper.settings(now.on, id)) : setChosen(id))}
              />
            </div>
            <Row title="Your key" text="Windows keeps it on this PC." end={<Button onClick={() => setAsked(true)}>Remove key</Button>} />
          </Group>
        )}
        {asked && (
          <Question
            title="Remove the key?" no="Keep" yes="Remove" doing="Removing…"
            text={`${here ? 'This turns the helper off until somebody turns it on again. ' : ''}The key itself works until you delete it at ${rented ?? name}.`}
            action={() => helper.forget(maker).finally(refresh).then(() => {})} onClose={() => setAsked(false)}
          />
        )}
      </div>
    </Page>
  )
}

/** The service that the helper works with, or would work with. */
const working = ({ makers, model }: Helper) => makers.find(({ models }) => models.some(({ id }) => id === model)) ?? makers[0]

function Models({ models, value, onChange }: { models: Helper['makers'][number]['models']; value: string; onChange: (id: string) => void }) {
  return (
    <fieldset className="space-y-3">
      <legend className="font-semibold">Which one does the work</legend>
      {models.map(({ id, name }) => (
        <label key={id} className="flex gap-3 py-0.5">
          <input type="radio" name="model" checked={value === id} onChange={() => onChange(id)} className="mt-0.5 h-4 w-4 shrink-0 accent-accent" />
          <span>
            <span className="block">{name}</span>
            <span className="block text-note text-quiet">{about[id]}</span>
          </span>
        </label>
      ))}
      <p className="text-note text-quiet">These are estimates. The helper tells you the approximate cost after each task.</p>
    </fieldset>
  )
}
