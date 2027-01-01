declare module '*/wasm/nodedesk_web.js' {
  const init: (input: unknown) => Promise<unknown>
  export default init
  export const WebLink: new () => import('./link').WebLink
}
