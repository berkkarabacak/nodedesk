export const HOUR = 60 * 60 * 1000

export type Yes = { token: string; until: number }

export type SignIn = {
  configured: boolean
  yes: () => Promise<Yes>
}
