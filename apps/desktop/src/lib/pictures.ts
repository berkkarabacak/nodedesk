import { videoCodec, videoHeader, type Picture } from './media'

/** How often a key picture is asked for while nothing can be shown. */
const ASK_AGAIN = 1000
/** A decoder that holds pictures back for so long is stuck. Some never say so, and then the picture would stand still for good. */
const STUCK = 2000

type Tell = {
  /** This picture and all before it are on the screen or were dropped. */
  shown(id: number): void
  /** Nothing can be shown until a key picture comes. */
  needKey(): void
  /** The canvas got its first picture, or one of another size. */
  resized(): void
}

/** Shows the pictures of another PC on an empty canvas, each one as soon as it is decoded. */
export class Pictures {
  private readonly paper: CanvasRenderingContext2D | null
  private decoder: VideoDecoder | null = null
  private header = ''
  private last = 0
  private wantKey = true
  private asking = 0
  private waiting = 0
  /** The decoder in use has shown a picture. */
  private works = false
  private filmed = false
  private hardware: HardwareAcceleration = 'prefer-hardware'

  constructor(private readonly canvas: HTMLCanvasElement, private readonly tell: Tell) {
    this.paper = canvas.getContext('2d', { alpha: false })
  }

  take({ id, key, data }: Picture) {
    if (this.filmed) return
    this.last = id
    if (this.wantKey && !key) return this.drop()
    try {
      if (key) this.prepare(data)
      this.decoder?.decode(new EncodedVideoChunk({ type: key ? 'key' : 'delta', timestamp: id, data }))
      this.wantKey = false
      if (!this.waiting) this.wait(true)
    } catch {
      this.drop()
    }
  }

  /** Shows a picture that the browser decoded by itself. From then on no other ones count. */
  film(film: HTMLVideoElement) {
    if (!this.filmed) {
      this.close()
      this.filmed = true
    }
    this.draw(film, film.videoWidth, film.videoHeight)
  }

  /** What comes next has nothing to do with what came before. */
  restart() {
    if (this.decoder && this.decoder.state !== 'closed') this.decoder.close()
    this.decoder = null
    this.wantKey = true
    this.wait(false)
  }

  close() {
    this.restart()
    clearTimeout(this.asking)
  }

  private prepare(picture: Uint8Array) {
    const header = videoHeader(picture)
    if (!header) throw new Error('A key picture without a description')
    if (this.decoder?.state === 'configured' && header === this.header) return
    this.restart()
    this.header = header
    this.works = false
    this.decoder = new VideoDecoder({
      output: picture => this.show(picture),
      error: () => this.fail(),
    })
    this.decoder.configure({
      codec: videoCodec(header),
      optimizeForLatency: true,
      hardwareAcceleration: this.hardware,
    })
  }

  private show(picture: VideoFrame) {
    const { timestamp } = picture
    this.draw(picture, picture.displayWidth, picture.displayHeight)
    picture.close()
    this.works = true
    this.wait(timestamp !== this.last)
    this.tell.shown(timestamp)
  }

  private draw(picture: VideoFrame | HTMLVideoElement, width: number, height: number) {
    if (this.canvas.width !== width || this.canvas.height !== height) {
      Object.assign(this.canvas, { width, height })
      this.tell.resized()
    }
    this.paper?.drawImage(picture, 0, 0)
  }

  /** Watches the time until the next picture, if there is one to wait for. */
  private wait(more: boolean) {
    clearTimeout(this.waiting)
    this.waiting = more ? window.setTimeout(() => this.fail(), STUCK) : 0
  }

  private fail() {
    // Some PCs can only do this without their video hardware.
    if (!this.works) this.hardware = 'no-preference'
    this.drop()
  }

  private drop() {
    this.restart()
    this.tell.shown(this.last)
    this.ask()
  }

  private ask() {
    if (this.asking) return
    this.tell.needKey()
    this.asking = window.setTimeout(() => {
      this.asking = 0
      if (this.wantKey) this.ask()
    }, ASK_AGAIN)
  }
}
