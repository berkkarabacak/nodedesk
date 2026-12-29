import { level } from './level'

/** Samples per second. More is not needed for a voice. */
export const RATE = 16_000
/** So many pieces of 20 milliseconds wait at most. Words that come much later help nobody. */
const WAITING = 10

/** Windows does not allow it, there is none, or something else is wrong. */
export type Problem = 'refused' | 'none' | 'failed'

export const problemOf = (error: unknown): Problem => {
  const name = error instanceof DOMException ? error.name : ''
  return name === 'NotAllowedError' ? 'refused' : name === 'NotFoundError' ? 'none' : 'failed'
}

/** The microphone of this PC. It is on until `close`. Nothing of it is kept. */
export class Microphone {
  /** Gets what it hears. */
  words: ((piece: Int16Array) => void) | null = null
  private constructor(private stream: MediaStream, private context: AudioContext, private ear: AnalyserNode) {}

  /** An empty `id` is the one that Windows uses, and so is one that is not there any more. `lost`: it was unplugged. */
  static async open(id: string, lost: () => void): Promise<Microphone> {
    const audio = { deviceId: id || undefined, echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 }
    const stream = await navigator.mediaDevices.getUserMedia({ audio })
    const context = new AudioContext({ sampleRate: RATE, latencyHint: 'interactive' })
    const microphone = new Microphone(stream, context, context.createAnalyser())
    try {
      await context.audioWorklet.addModule('/words.js')
      const source = context.createMediaStreamSource(stream)
      const words = new AudioWorkletNode(context, 'words', { numberOfOutputs: 0, channelCount: 1, channelCountMode: 'explicit' })
      words.port.onmessage = ({ data }) => microphone.words?.(data)
      source.connect(microphone.ear)
      source.connect(words)
      stream.getAudioTracks()[0].onended = lost
      return microphone
    } catch (error) {
      microphone.close()
      throw error
    }
  }

  level = () => level(this.ear)

  close() {
    this.words = null
    this.stream.getTracks().forEach(track => { track.onended = null; track.stop() })
    void this.context.close()
  }
}

/** Hands pieces over one after the other, because two of them on their way could overtake each other. */
export function inOrder(say: (samples: Int16Array) => Promise<unknown>) {
  let waiting: Int16Array[] = []
  let busy = false
  async function go() {
    busy = true
    while (waiting.length) {
      const pieces = waiting
      waiting = []
      const all = new Int16Array(pieces.reduce((length, piece) => length + piece.length, 0))
      pieces.reduce((at, piece) => { all.set(piece, at); return at + piece.length }, 0)
      await say(all).catch(() => {})
    }
    busy = false
  }
  return (piece: Int16Array) => {
    waiting = [...waiting, piece].slice(-WAITING)
    if (!busy) void go()
  }
}
