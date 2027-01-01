/** The part of the generated WebLink class that the adapter uses. */
export type WebLink = {
  open: () => Promise<void>
  id: () => string
  listen: (
    message: (json: string) => void,
    media: (bytes: Uint8Array) => void,
    link: (json: string) => void,
  ) => void
  connect: (id: string) => void
  send: (json: string) => void
  shown: (id: number) => void
  close: () => void
  free: () => void
}
