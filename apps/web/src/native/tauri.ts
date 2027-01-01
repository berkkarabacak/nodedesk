/** Small browser equivalents used by the shared viewer. */
export class Channel<T> {
  static next = 1
  readonly id = Channel.next++
  constructor(private readonly tell: (value: T) => void) {}
  send(value: T) { this.tell(value) }
}

export function invoke<T>(): Promise<T> {
  return Promise.reject(new Error('That is not available in a browser.'))
}

export function listen<T>(name: string, tell: (event: { payload: T }) => void): Promise<() => void> {
  void name
  void tell
  return Promise.resolve(() => {})
}

export function getCurrentWindow() {
  return { label: 'main', close: () => Promise.resolve() }
}

export function getCurrentWebview() {
  return {
    onDragDropEvent: (tell: (event: never) => void) => {
      void tell
      return Promise.resolve(() => {})
    },
  }
}
