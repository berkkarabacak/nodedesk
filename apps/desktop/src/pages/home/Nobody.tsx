import { Group } from '../../components/Group'
import { Status } from '../../components/parts'
import { APPEARS, nobody, second } from '../../lib/words'
import { Drawing } from './Drawing'
import { LinkStep, Step } from './Steps'

/** In place of the devices, while there is no other one. */
export function Nobody({ email }: { email: string | null }) {
  const [install, [signIn, account]] = second(email ?? '')
  return (
    <section aria-labelledby="nobody" className="mx-auto grid w-full max-w-[544px] flex-1 content-center pb-10 low:pb-4">
      <Drawing missing className="mx-auto mb-7 w-60 high:w-72 low:mb-4 low:w-36" />
      <h2 id="nobody" className="mb-6 text-center text-xl font-semibold low:mb-4">{nobody[0]}</h2>
      <Group list>
        <LinkStep n={1} words={install} look="main" />
        {/* Two accounts are the usual reason for a missing device. */}
        <Step n={2} title={signIn} text={account && <span className="select-text text-ink">{account}</span>} />
      </Group>
      <div className="mt-5 flex justify-center low:mt-4"><Status light="asking">{APPEARS}</Status></div>
    </section>
  )
}
