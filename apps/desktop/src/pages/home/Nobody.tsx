import { nobody } from '../../lib/words'
import { Drawing } from './Drawing'

/** In place of the devices, while there is no other one. */
export function Nobody({ email }: { email: string | null }) {
  return (
    <section aria-labelledby="nobody" className="mx-auto grid w-full max-w-[544px] flex-1 content-center pb-10 text-center low:pb-4">
      <Drawing missing className="mx-auto mb-7 w-60 high:w-72 low:mb-4 low:w-36" />
      <h2 id="nobody" className="text-xl font-semibold">{nobody[0]}</h2>
      <p className="mx-auto mt-2 max-w-md text-balance text-soft">{nobody[1]}</p>
      {email && <p className="mt-2 break-words text-note text-quiet"><span className="sr-only">Signed in as </span>{email}</p>}
    </section>
  )
}
