import licence from '../../../../LICENSE?raw'
import notices from '../../../../THIRD_PARTY_NOTICES.md?raw'
import { card, Page } from '../components/parts'

/** The notices without the marks that make tables and links on the web. */
const plain = notices
  .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
  .replace(/^\|[ |-]+\|\r?\n/gm, '')
  .replace(/^\| (.+) \|/gm, (_, row: string) => row.split(' | ').join('  ·  '))
  .replace(/^#+ |^```.*$|`/gm, '')

export default function Licences({ onBack }: { onBack: () => void }) {
  return (
    <Page title="Licences" onBack={onBack}>
      {[plain, licence].map((text, n) => (
        <pre key={n} className={`${card} select-text whitespace-pre-wrap break-words p-5 text-[13px] leading-relaxed text-quiet`} style={{ fontFamily: 'inherit' }}>
          {text.trim()}
        </pre>
      ))}
    </Page>
  )
}
