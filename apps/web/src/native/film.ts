/** Says which address this browser has on the internet. The PC asks the same one. */
const MIRROR = 'stun:stun.l.google.com:19302'
/** What is known of the addresses after this time has to be enough. */
const GATHER = 1000
/** A direct way is found within this time or not at all. */
const GIVE_UP = 20_000
/** Longer messages take the long way. */
const SHORT = 16 * 1024

type Way = {
  /** Says something over the forwarding server. */
  say: (json: string) => void
  /** The PC said something over the short way. */
  heard: (json: string) => void
  /** A picture is there. */
  show: (film: HTMLVideoElement) => void
  /** It was in use and is gone. */
  gone: () => void
  /** Puts the time of now into a message. */
  dated: (json: string) => string
}

/**
 * The short way to a PC: the connection that browsers have for video calls. The two agree on it over the forwarding
 * server, where nobody else can read or change what they say. The PC's side is `crates/host/src/film.rs`.
 */
export class Film {
  private readonly peer = new RTCPeerConnection({ iceServers: [{ urls: MIRROR }] })
  private readonly talk = this.peer.createDataChannel('talk')
  private readonly video = document.createElement('video')
  /** What this page says goes over the short way. */
  private used = false
  /** What the PC said there before its last word over the long way arrived. Null afterwards. */
  private early: string[] | null = []
  private over = false
  private readonly giveUp: number

  constructor(private readonly way: Way) {
    const { receiver } = this.peer.addTransceiver('video', { direction: 'recvonly' })
    // Every picture as soon as it is there.
    if ('jitterBufferTarget' in receiver) receiver.jitterBufferTarget = 0
    Object.assign(this.video, { muted: true, autoplay: true, playsInline: true })
    this.peer.ontrack = ({ track }) => {
      this.video.srcObject = new MediaStream([track])
      void this.video.play().catch(() => {})
      this.watch(receiver)
    }
    this.peer.onconnectionstatechange = () => {
      if (this.peer.connectionState === 'failed') this.end()
    }
    this.talk.onopen = () => {
      clearTimeout(this.giveUp)
      // Nothing goes the long way after this, so nothing can overtake anything.
      way.say('{"t":"direct"}')
      this.used = true
    }
    this.talk.onclose = () => this.end()
    this.talk.onmessage = ({ data }) => {
      if (this.early) this.early.push(String(data))
      else way.heard(String(data))
    }
    this.giveUp = window.setTimeout(() => this.end(), GIVE_UP)
    void this.offer().catch(() => this.end())
  }

  /** True if it goes the short way. */
  send(json: string): boolean {
    if (!this.used || this.over || json.length > SHORT / 3) return false
    this.talk.send(this.way.dated(json))
    return true
  }

  /** The PC's answer came. */
  answered(sdp: string) {
    void this.peer.setRemoteDescription({ type: 'answer', sdp }).catch(() => this.end())
  }

  /** The PC says everything over the short way from now on. */
  direct() {
    const early = this.early ?? []
    this.early = null
    early.forEach(this.way.heard)
  }

  close() {
    this.over = true
    clearTimeout(this.giveUp)
    this.peer.close()
    this.video.srcObject = null
  }

  private end() {
    if (this.over) return
    this.close()
    if (this.used) this.way.gone()
  }

  private async offer() {
    await this.peer.setLocalDescription()
    await new Promise<void>(done => {
      const look = () => { if (this.peer.iceGatheringState === 'complete') done() }
      this.peer.onicegatheringstatechange = look
      look()
      setTimeout(done, GATHER)
    })
    const sdp = this.peer.localDescription?.sdp
    if (sdp && !this.over) this.way.say(JSON.stringify({ t: 'film', offer: sdp }))
  }

  private watch(receiver: RTCRtpReceiver) {
    const seen = (_: number, about: VideoFrameCallbackMetadata) => {
      if (this.over) return
      this.way.show(this.video)
      // Not every browser says it with the picture.
      const stamp = about.rtpTimestamp ?? receiver.getSynchronizationSources()[0]?.rtpTimestamp
      if (stamp !== undefined && this.talk.readyState === 'open') this.talk.send(JSON.stringify({ stamp }))
      this.video.requestVideoFrameCallback(seen)
    }
    this.video.requestVideoFrameCallback(seen)
  }
}
