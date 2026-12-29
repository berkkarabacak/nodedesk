// Collects what the microphone hears and hands it over in pieces of 20 milliseconds, see src/lib/microphone.ts.
// The browser runs this beside the page, so that a busy page makes no gaps.

class Words extends AudioWorkletProcessor {
  constructor() {
    super()
    this.piece = new Int16Array(sampleRate / 50)
    this.length = 0
  }

  process([[samples]]) {
    for (const sample of samples ?? []) {
      this.piece[this.length++] = Math.max(-1, Math.min(1, sample)) * 32767
      if (this.length < this.piece.length) continue
      this.port.postMessage(this.piece.slice())
      this.length = 0
    }
    return true
  }
}

registerProcessor('words', Words)
