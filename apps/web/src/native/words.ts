import { news as desktopNews } from '@desktop/lib/words'

export * from '@desktop/lib/words'

/** One short explanation for each end that is different in a browser. */
export const news: typeof desktopNews = (link, screen, seen, pc, waking) => {
  if (link.state === 'ended' && link.why === 'off') {
    return 'This PC does not let browsers in. Turn on Allow control from a browser in NodeDesk on that PC.'
  }
  if (link.state === 'ended' && link.why === 'removed') return 'Your hour is over. Sign in again to go on.'
  if (screen === 'locked') return 'This PC is locked. A browser cannot unlock it.'
  return desktopNews(link, screen, seen, pc, waking)
}
