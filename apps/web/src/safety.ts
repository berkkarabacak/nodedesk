/** The app runs only in its own tab, never inside another page. */
export function topLevel(window: Window): boolean {
  return window.top === window.self
}
