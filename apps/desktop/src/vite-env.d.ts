/// <reference types="vite/client" />

/** Only some browsers have this, so the types of the platform leave it out. */
interface Navigator {
  readonly keyboard?: { lock(): Promise<void>; unlock(): void }
}
