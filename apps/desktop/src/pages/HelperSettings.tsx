import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { useAttempt } from '../components/attempt'
import { Button, card, field, Page, Question, Switch } from '../components/parts'
import { helper, PRIVACY, type Helper } from '../lib/remote'

const KEYS = 'https://platform.claude.com/keys/api-keys'
const LIMIT = 'https://platform.claude.com/spending/spend-limits'

/** Estimates for 20 steps, from the prices of December 2026. */
const about: Record<string, string> = {
  'claude-opus-5-6': 'The most capable. A task with 20 steps costs about 65 US cents.',
  'claude-sonnet-5-6': 'Good for most tasks. The same task costs about 30 US cents.',
  'claude-haiku-5-5': 'For simple tasks. The same task costs about 2 US cents.',
}

const link = 'text-accent hover:underline'

/** Whether the devices may give orders to an AI on this PC, and what the person has to know before that. */
export default function HelperSettings({ onBack }: { onBack: () => void }) {
  const { problem, busy, attempt } = useAttempt()
  const [now, setNow] = useState<Helper | null>(null)
  const [key, setKey] = useState('')
  const [model, setModel] = useState('')
  const [news, setNews] = useState('')
  const [asked, setAsked] = useState(false)

  const refresh = useCallback(async () => {
    const next = await helper.status()
    setNow(next)
    setModel(next.model)
  }, [])
  useEffect(() => void refresh().catch(() => {}), [refresh])

  /** What is shown is what really holds, also after something went wrong. */
  const change = (action: () => Promise<void>) => attempt(() => action().finally(refresh))

  async function start(event: FormEvent) {
    event.preventDefault()
    if (busy || !key.trim()) return
    if (!(await change(() => helper.start(key, model)))) return
    setKey('')
    setNews('The helper is on. Open this PC on your phone or on another PC and press the button AI helper there.')
  }

  return (
    <Page title="AI helper" onBack={onBack}>
      <p className="px-1 leading-relaxed text-quiet">
        On your phone or another PC, say what you want done here, for example “Open the newest file in Downloads”.
        Claude, an AI made by Anthropic, looks at the screen of this PC and uses its mouse and keyboard while you
        watch. It works only while one of your devices is connected.
      </p>
      <section aria-labelledby="risks">
        <h2 id="risks" className="mb-2 px-1 font-semibold text-quiet">{now?.on ? 'Good to know' : 'Before you turn it on'}</h2>
        <ul className={`${card} list-disc space-y-2 py-4 pl-9 pr-5 leading-relaxed marker:text-quiet`}>
          <li>
            It can make mistakes, and you are responsible for what it does here. You can stop it at any time on the
            device you are watching with, and it pauses as soon as you click or type there.
          </li>
          <li>
            It is told to ask you before it sends, buys, deletes or installs something, and never to type passwords.
            That is not certain, so close what it must not see or touch.
          </li>
          <li>Websites, mails and documents can contain text that is made to trick an AI.</li>
          <li>
            While it works, pictures of the whole screen and what you write to it go to Anthropic, and not at any other
            time. <a href={PRIVACY + '#helper'} target="_blank" rel="noreferrer" className={link}>What happens to them there</a>
          </li>
          <li>
            You use your own key and pay Anthropic for it. NodeDesk earns nothing.{' '}
            <a href={LIMIT} target="_blank" rel="noreferrer" className={link}>Set a monthly limit</a> there to avoid
            surprises.
          </li>
        </ul>
      </section>
      {now && !now.key && (
        <form onSubmit={start} className={`${card} space-y-5 p-6`}>
          <label className="block">
            <span className="font-medium">Your key from Anthropic</span>
            <input
              type="password" value={key} onChange={event => setKey(event.target.value)} autoComplete="off" spellCheck={false}
              aria-describedby="key" className={`${field} mt-2`}
            />
            <span id="key" className="mt-2 block text-[13px] leading-relaxed text-quiet">
              <a href={KEYS} target="_blank" rel="noreferrer" className={link}>Make a key</a> with an account that has some
              credit. Choose a workspace under “Scope”, then copy the key and paste it here. Windows keeps it on this PC,
              and only Anthropic gets to see it.
            </span>
          </label>
          <Models models={now.models} value={model} onChange={setModel} />
          <Button look="main" type="submit" busy={busy} disabled={!key.trim()}>{busy ? 'Checking the key…' : 'Turn on the helper'}</Button>
        </form>
      )}
      {problem && <p role="alert" className="px-1 text-fail">{problem}</p>}
      <p role="status" className="px-1 empty:hidden">{now?.on ? news : ''}</p>
      {now?.key && (
        <div className={`${card} divide-y divide-line overflow-hidden`}>
          <Switch
            label="Let my devices use the helper" hint="When this is off, nothing goes to Anthropic. The key stays here."
            on={now.on} onChange={on => change(() => helper.settings(on, now.model))}
          />
          <div className="px-5 py-3.5">
            <Models models={now.models} value={now.model} onChange={id => change(() => helper.settings(now.on, id))} />
          </div>
          <div className="flex items-center gap-6 px-5 py-3.5">
            <p className="mr-auto">Windows keeps your key on this PC.</p>
            <Button onClick={() => setAsked(true)}>Remove key</Button>
          </div>
        </div>
      )}
      {asked && (
        <Question
          title="Remove the key?" no="Keep" yes="Remove" doing="Removing…"
          text="This turns the helper off until somebody enters a key again. The key itself works until you delete it at Anthropic."
          action={() => helper.forget().finally(refresh)} onClose={() => setAsked(false)}
        />
      )}
    </Page>
  )
}

function Models({ models, value, onChange }: { models: Helper['models']; value: string; onChange: (id: string) => void }) {
  return (
    <fieldset className="space-y-3">
      <legend className="font-medium">Which Claude does the work</legend>
      {models.map(({ id, name }) => (
        <label key={id} className="flex gap-3">
          <input type="radio" name="model" checked={value === id} onChange={() => onChange(id)} className="mt-0.5 h-4 w-4 shrink-0 accent-accent" />
          <span>
            <span className="block">{name}</span>
            <span className="block text-[13px] text-quiet">{about[id]}</span>
          </span>
        </label>
      ))}
      <p className="text-[13px] text-quiet">These are estimates. The helper tells you the approximate cost after each task.</p>
    </fieldset>
  )
}
