import { ShieldCheck } from 'lucide-react'
import type { MouseEvent } from 'react'
import { useAttempt } from '../../components/attempt'
import { Group } from '../../components/Group'
import { Button, buttonLook, Title } from '../../components/parts'
import { account, PRIVACY, WEBSITE, type Account, type Problem } from '../../lib/remote'
import { first, signingIn } from '../../lib/words'
import { Drawing } from './Drawing'
import { LinkStep, Step } from './Steps'
import { Update } from './Update'

/** Everything else is news and no reason for a colour. */
const colours: Partial<Record<Problem, string>> = { noInternet: 'text-warn', full: 'text-warn', unavailable: 'text-fail', failed: 'text-fail' }

/** The page of somebody who is not signed in. Its parts keep their places whatever happens. */
export function SignIn({ now }: { now: Account }) {
  const { problem, busy, attempt } = useAttempt()
  const [title, text] = signingIn(now)
  const opening = now.state === 'opening'
  const google = !opening && now.problem !== 'unavailable'
  const [here, there] = first
  const colour = (!opening && now.problem && colours[now.problem]) || ''

  /** The second click of a double click was meant for the button that was in this place before. */
  const once = (action: () => Promise<void>) => (event: MouseEvent) => {
    if (event.detail < 2) void attempt(action)
  }

  return (
    // As much room below as the button for the settings has above, so that all this stands in the middle of the window.
    <main className="mx-auto mb-4 grid min-h-[calc(100vh-7rem)] max-w-[544px] content-center">
      <Drawing busy={opening} className="mx-auto mb-8 w-60 high:mb-10 high:w-72 low:mb-4 low:w-36 [@media(max-height:400px)]:hidden" />
      <Title aria-describedby="next" className={`text-balance text-center font-display text-title font-semibold tracking-tight ${colour}`}>{title}</Title>
      <p id="next" role={problem ? 'alert' : undefined} className={`mx-auto mt-2 min-h-12 max-w-md text-balance text-center text-base low:min-h-10 low:text-sm ${problem ? 'text-fail' : 'text-soft'}`}>{problem || text}</p>
      <Update className="mt-6 low:mt-3" />
      <div className="mt-8 low:mt-5">
        <Group list>
          {google
            ? <Step n={1} title={here[0]} text={here[1]} end={<GoogleButton busy={busy} onClick={once(account.signIn)} />} />
            // The title of the page says what to do now. The row stays as high as it was.
            : <Step n={1} title={here[0]} end={
              <div className="flex min-h-10 flex-wrap gap-2">
                {opening ? <>
                  <Button onClick={once(account.signIn)}>Show the page again</Button>
                  <Button look="text" onClick={once(account.cancel)}>Cancel</Button>
                </> : <>
                  <a href={WEBSITE} target="_blank" rel="noreferrer" className={buttonLook('main')}>Get the newest NodeDesk</a>
                  <Button busy={busy} onClick={once(account.signIn)}>Try again</Button>
                </>}
              </div>
            } />}
          <LinkStep n={2} words={there} />
        </Group>
      </div>
      <p className="mt-6 flex items-start gap-2.5 px-5 text-note text-quiet low:mt-4">
        <ShieldCheck aria-hidden="true" size={16} className="mt-px shrink-0" />
        <span>
          NodeDesk sees only your e-mail address, its own list of your devices and your NodeDesk settings. Nothing else in your Google account.{' '}
          <a href={PRIVACY} target="_blank" rel="noreferrer" className="text-accent underline-offset-2 hover:underline">Privacy</a>
        </span>
      </p>
    </main>
  )
}

/** Google decides how this looks: the colours, the sizes and the distances. */
function GoogleButton({ busy, onClick }: { busy: boolean; onClick: (event: MouseEvent) => void }) {
  return (
    <button
      type="button" aria-disabled={busy || undefined} onClick={event => busy || onClick(event)}
      className="inline-flex h-10 items-center gap-2.5 whitespace-nowrap rounded-full border border-[#747775] bg-white px-3 text-sm font-medium text-[#1f1f1f] transition-colors hover:bg-[#eeeeee] active:bg-[#e6e6e6] aria-disabled:opacity-60"
    >
      <svg aria-hidden="true" viewBox="0 0 48 48" className="h-5 w-5 shrink-0">
        <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z" />
        <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z" />
        <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z" />
        <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z" />
      </svg>
      Sign in with Google
    </button>
  )
}
