import { level } from './level'
import { fromBase64, soundCodec, type Packet, type SoundFormat } from './media'

/** Seconds that sound waits before it is played, so that small delays are not heard. */
const WAIT = 0.08
/** Where delays are longer, it waits a little longer than they are, up to this. */
const LONGEST = 0.25
const MORE = 0.02
/** Sound that would wait so much longer than the rest is left out, so that it does not lag behind the picture. */
const SLACK = 0.04
/** Microseconds without sound that are a pause on the other PC and not a delay on the way. */
const PAUSE = 100_000

/** Plays the sound of another PC. If something is missing for that, the pictures go on without it. */
export class Sound {
  private speaker: AudioContext | null = null
  /** Hears what is played. */
  private ear: AnalyserNode | null = null
  /** The loudspeaker. Empty: the one that Windows uses. */
  private id = ''
  private decoder: AudioDecoder | null = null
  private wait = WAIT
  /** When the next piece begins. */
  private next = 0
  /** When the last packet was recorded, and if there was a pause before it. */
  private at = 0
  private paused = true

  format({ rate, channels, config }: SoundFormat) {
    this.close()
    try {
      const description = fromBase64(config)
      this.speaker = new AudioContext({ sampleRate: rate, latencyHint: 'interactive' })
      this.ear = this.speaker.createAnalyser()
      this.ear.connect(this.speaker.destination)
      this.move()
      this.decoder = new AudioDecoder({ output: piece => this.play(piece), error: () => this.close() })
      this.decoder.configure({ codec: soundCodec(description), sampleRate: rate, numberOfChannels: channels, description })
    } catch {
      this.close()
    }
  }

  packet({ at, data }: Packet) {
    if (this.decoder?.state !== 'configured') return
    this.paused ||= at - this.at > PAUSE
    this.at = at
    this.decoder.decode(new EncodedAudioChunk({ type: 'key', timestamp: at, data }))
  }

  /** Plays on this loudspeaker from now on. If it is gone, everything goes on where it was. */
  use(id: string) {
    this.id = id
    this.move()
  }

  /** How loud it is now, from 0 to 100. */
  level = () => level(this.ear)

  close() {
    if (this.decoder && this.decoder.state !== 'closed') this.decoder.close()
    void this.speaker?.close()
    this.decoder = this.speaker = this.ear = null
    this.wait = WAIT
    this.next = this.at = 0
    this.paused = true
  }

  private move() {
    // TypeScript does not know this part of the browser yet.
    const speaker = this.speaker as (AudioContext & { sinkId?: string; setSinkId?: (id: string) => Promise<void> }) | null
    if (speaker && this.id !== (speaker.sinkId ?? '')) void speaker.setSinkId?.(this.id).catch(() => {})
  }

  private play(piece: AudioData) {
    const { speaker, ear } = this
    const now = speaker?.currentTime ?? 0
    if (speaker && ear && this.next <= now + this.wait + SLACK) {
      if (this.next <= now) this.begin(now)
      const buffer = speaker.createBuffer(piece.numberOfChannels, piece.numberOfFrames, piece.sampleRate)
      for (let channel = 0; channel < piece.numberOfChannels; channel++) {
        piece.copyTo(buffer.getChannelData(channel), { planeIndex: channel, format: 'f32-planar' })
      }
      const source = new AudioBufferSourceNode(speaker, { buffer })
      source.connect(ear)
      source.start(this.next)
      this.next += buffer.duration
    }
    piece.close()
  }

  /** Nothing is left to play. If the next piece was only late, the ones after it wait longer, so that this is not heard again. */
  private begin(now: number) {
    const needed = this.wait + now - this.next
    if (!this.paused && needed < LONGEST) this.wait = Math.min(needed + MORE, LONGEST)
    this.paused = false
    this.next = now + this.wait
  }
}
