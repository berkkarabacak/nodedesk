/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_GOOGLE_CLIENT_ID?: string
  readonly VITE_PRETEND?: string
  readonly VITE_PRETEND_PC?: string
  /** The e-mail address of somebody at the pretended Google at `NODEDESK_GOOGLE`. */
  readonly VITE_PRETEND_PERSON?: string
}

interface Navigator {
  readonly keyboard?: { lock(): Promise<void>; unlock(): void }
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}
