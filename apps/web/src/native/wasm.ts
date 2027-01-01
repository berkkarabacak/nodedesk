import type { WebLink } from './link'

/** Loads the module built from crates/web, once for this page. */
export async function makeWebLink(): Promise<WebLink> {
  const [{ default: init, WebLink: Made }, { default: address }] = await Promise.all([
    // @ts-ignore The native script generates this module before the app build.
    import('../wasm/nodedesk_web.js'),
    import('../wasm/nodedesk_web_bg.wasm?url'),
  ])
  await init(address)
  const link = new Made() as WebLink
  await link.open()
  return link
}
