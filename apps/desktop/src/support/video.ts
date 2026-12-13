type Bytes = Uint8Array<ArrayBuffer>
type Codec = 'jpeg' | 'vp8'

export async function capture() {
  if (!navigator.mediaDevices?.getDisplayMedia) throw Error('Screen sharing needs the included Windows web runtime.')
  return navigator.mediaDevices.getDisplayMedia({
    video: { frameRate: { ideal: 20, max: 24 }, width: { ideal: 1600, max: 1920 } },
    audio: false,
  })
}

// Bound unacknowledged frames even when the WebSocket itself still accepts writes.
// The VP8 encoder sees no frames during backpressure, so its reference chain is intact.
export async function prepareVideo(stream: MediaStream, wantVp8: boolean,
  send: (data: Bytes, key: boolean) => void, fail: () => void) {
  const video = document.createElement('video')
  video.muted = true
  video.srcObject = stream
  await video.play()
  const surface = document.createElement('canvas')
  const ctx = surface.getContext('2d', { alpha: false })
  if (!ctx || !video.videoWidth || !video.videoHeight) throw Error('Windows could not start screen capture.')
  const ratio = Math.min(1, 1600 / video.videoWidth, 1000 / video.videoHeight)
  const width = surface.width = Math.max(2, 2 * Math.round(video.videoWidth * ratio / 2))
  const height = surface.height = Math.max(2, 2 * Math.round(video.videoHeight * ratio / 2))
  let stopped = false, outstanding = 0, serial = 0, timer = 0, encoding = false
  let encoder: VideoEncoder | undefined
  const config: VideoEncoderConfig = { codec:'vp8', width, height, bitrate: 2400000, framerate: 20, latencyMode: 'realtime' }
  if (wantVp8 && typeof VideoEncoder === 'function' && (await VideoEncoder.isConfigSupported(config).catch(() => null))?.supported) {
    encoder = new VideoEncoder({
      output(chunk) {
        if (stopped) return
        if (chunk.byteLength > 500000) { fail(); return }
        const bytes = new Uint8Array(chunk.byteLength)
        chunk.copyTo(bytes)
        send(bytes, chunk.type === 'key')
      },
      error() { if (!stopped) fail() },
    })
    encoder.configure(config)
  }
  async function tick() {
    if (stopped || encoding || outstanding >= 3 || video.readyState < 2) return
    encoding = true
    try {
      ctx!.drawImage(video, 0, 0, width, height)
      if (encoder) {
        const frame = new VideoFrame(surface, { timestamp: Math.round(performance.now()*1000) })
        try { encoder.encode(frame, { keyFrame: serial++ % 60 === 0 }); outstanding++ }
        finally { frame.close() }
      } else {
        const blob = await new Promise<Blob | null>(res => surface.toBlob(res, 'image/jpeg', 0.68))
        if (!blob || blob.size > 500000) throw Error()
        const data = new Uint8Array(await blob.arrayBuffer())
        if (!stopped) { outstanding++; send(data, true) }
      }
    } catch { if (!stopped) fail() }
    finally { encoding = false }
  }
  const codec: Codec = encoder ? 'vp8' : 'jpeg'
  return {
    codec,
    start() { timer = window.setInterval(() => void tick(), encoder ? 50 : 125) },
    ack() { outstanding = Math.max(0, outstanding - 1) },
    stop() {
      stopped = true
      clearInterval(timer)
      video.pause()
      video.srcObject = null
      if (encoder && encoder.state !== 'closed') encoder.close()
    },
  }
}

export function receiver(canvas: HTMLCanvasElement, codec: Codec, ack: () => void, fail: () => void) {
  let decoder: VideoDecoder | undefined, stopped = false, timestamp = 0
  const ctx = canvas.getContext('2d', { alpha: false })
  if (!ctx) throw Error('Display unavailable.')
  function draw(source: VideoFrame | ImageBitmap, w: number, h: number) {
    try {
      if (stopped) return
      if (w < 1 || h < 1 || w * h > 4096000) { fail(); return }
      if (canvas.width !== w) canvas.width = w
      if (canvas.height !== h) canvas.height = h
      ctx!.drawImage(source, 0, 0)
      ack()
    } finally { source.close() }
  }
  if (codec === 'vp8') {
    decoder = new VideoDecoder({
      output: f => draw(f, f.displayWidth, f.displayHeight),
      error: () => { if (!stopped) fail() },
    })
    decoder.configure({ codec: 'vp8', optimizeForLatency: true })
  }
  return {
    async show(data: Bytes, key: boolean) {
      if (decoder) {
        if (decoder.decodeQueueSize > 6) throw Error('Decoder overloaded.')
        decoder.decode(new EncodedVideoChunk({ type: key ? 'key' : 'delta', timestamp: timestamp += 50000, data }))
      } else {
        const bitmap = await createImageBitmap(new Blob([data], {type:'image/jpeg'}))
        draw(bitmap, bitmap.width, bitmap.height)
      }
    },
    stop() {
      stopped = true
      if (decoder && decoder.state !== 'closed') decoder.close()
      ctx.clearRect(0, 0, canvas.width, canvas.height)
    },
  }
}

// The rendering canvas preserves aspect ratio. Ignore clicks in the letterbox.
export function position(rect: Pick<DOMRect, 'left'|'top'|'width'|'height'>, x: number, y: number) {
  if (rect.width <= 0 || rect.height <= 0) return null
  const nx = (x - rect.left) / rect.width, ny = (y - rect.top) / rect.height
  if (nx < 0 || ny < 0 || nx > 1 || ny > 1) return null
  return { x: Math.round(nx * 65535), y: Math.round(ny * 65535) }
}
