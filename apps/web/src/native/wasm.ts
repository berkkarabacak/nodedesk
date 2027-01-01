import type { WebLink } from './link'

type Made = new () => WebLink
let loading: Promise<Made> | null = null

/** The module built from crates/web. A second copy of its memory would break the links of the first one. */
function load(): Promise<Made> {
  loading ??= (async () => {
    const [{ default: init, WebLink }, { default: address }] = await Promise.all([
      import('../wasm/nodedesk_web.js'),
      import('../wasm/nodedesk_web_bg.wasm?url'),
    ])
    await init({ module_or_path: address })
    return WebLink as Made
  })()
  loading.catch(() => { loading = null })
  return loading
}

export async function makeWebLink(): Promise<WebLink> {
  const link = new (await load())()
  await link.open()
  return link
}
