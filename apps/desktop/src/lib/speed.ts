export type Speed = 'good' | 'slow' | 'verySlow'

/** From so many milliseconds to the other PC and back on. The same numbers as on the phone. */
const SLOW = 150
const VERY_SLOW = 400

/** How quick a connection is, from the last times that were measured. */
export class Pace {
  private times: number[] = []

  add(ms: number): Speed {
    this.times = [...this.times.slice(-4), ms]
    // One slow answer does not make a slow connection.
    if (this.times.length < 3) return 'good'
    const usual = [...this.times].sort((a, b) => a - b)[this.times.length >> 1]
    return usual < SLOW ? 'good' : usual < VERY_SLOW ? 'slow' : 'verySlow'
  }

  forget() {
    this.times = []
  }
}
