/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_GOOGLE_CLIENT_ID?: string
  readonly VITE_PRETEND?: string
  readonly VITE_PRETEND_PC?: string
}

interface Navigator {
  readonly keyboard?: { lock(): Promise<void>; unlock(): void }
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}
