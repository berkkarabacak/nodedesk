import { invoke } from '@tauri-apps/api/core'
import { connect, type Message, type Role, type Control } from './channel'
import { capture, prepareVideo, receiver } from './video'

type Events = {
  waiting: () => void
  approve: (check:string) => void
  live: (control:boolean) => void
  failed: (message:string) => void
}
export function session(role: Role, code: string, address: string, canvas: HTMLCanvasElement, ui: Events) {
  let stream: MediaStream | undefined
  let sender: Awaited<ReturnType<typeof prepareVideo>> | undefined
  let viewer: ReturnType<typeof receiver> | undefined
  let active = true, authenticated = false, peerVp8 = false, controlling = false
  let lease = '', watchdog = 0, consentTimer = 0, lastHeartbeat = Date.now()
  function revoke() {
    window.clearInterval(watchdog)
    const token = lease
    lease = ''
    if (token) void invoke('end_control', {token}).catch(() => {})
    controlling = false
  }
  function stopControl() {
    revoke()
    if (active) {
      link.json({kind:'viewOnly'})
      ui.live(false)
    }
  }
  function freeCapture() {
    sender?.stop()
    sender = undefined
    stream?.getTracks().forEach(track => track.stop())
    stream = undefined
  }
  function abortVideo() { link.close('Video stopped. Check the display and start a new session.') }
  async function message(m: Message) {
    if (!active) return
    if (m.kind === 'alive') { lastHeartbeat = Date.now(); return }
    if (role === 'join') {
      if (m.kind === 'allow' && !viewer && (m.codec === 'vp8' || m.codec === 'jpeg')) {
        clearTimeout(consentTimer)
        viewer = receiver(canvas, m.codec, () => link.json({kind:'ack'}), abortVideo)
        controlling = m.control === true
        ui.live(controlling)
      } else if (m.kind === 'viewOnly' && viewer) {
        controlling = false
        ui.live(false)
      } else link.close('Unexpected session message.')
      return
    }
    if (m.kind === 'ack') { sender?.ack(); return }
    if (controlling && lease && sender && stream?.getVideoTracks()[0]?.readyState === 'live' &&
        (m.kind === 'pointer' || m.kind === 'wheel' || m.kind === 'key' || m.kind === 'reset')) {
      try { await invoke('support_input', {token:lease, event:m}) }
      catch { stopControl() }
    }
  }
  const link = connect({
    role, code, address, waiting: ui.waiting, message,
    ready(check, vp8) {
      authenticated = true
      peerVp8 = vp8
      lastHeartbeat = Date.now()
      consentTimer = window.setTimeout(() => link.close('Approval timed out.'), 120000)
      ui.approve(check)
    },
    async frame(data, key) {
      if (!viewer) { link.close('Video arrived before permission.'); return }
      await viewer.show(data, key)
    },
    closed(why) {
      active = false
      clearTimeout(consentTimer)
      revoke()
      freeCapture()
      viewer?.stop()
      ui.failed(why)
    },
  })
  return {
    close: link.close, stopControl,
    input(event: Control) {
      if (active && viewer && controlling && role === 'join') link.json(event)
    },
    async share(control: boolean) {
      if (!active || role !== 'host' || !authenticated || stream) return
      try {
        const media = await capture()
        if (!active) { media.getTracks().forEach(t => t.stop()); return }
        stream = media
        const track = media.getVideoTracks()[0]
        if (!track) throw Error('Select a screen to continue.')
        track.addEventListener('ended', () => link.close('Screen sharing stopped.'), {once:true})
        if (control && track.getSettings().displaySurface !== 'monitor') {
          throw Error('Choose Entire screen for control. For a single window use view only.')
        }
        if (control) {
          const token = await invoke<string>('request_control')
          if (!active || track.readyState !== 'live') {
            await invoke('end_control', {token})
            return
          }
          lease = token
          watchdog = window.setInterval(() => {
            if (Date.now() - lastHeartbeat > 10000 || track.readyState !== 'live') return link.close('Connection lost.')
            void invoke('support_input', {token, event:{kind:'renew'}}).catch(() => {
              if (active && token === lease) link.close('Remote control stopped on the sharing PC.')
            })
          }, 1500)
        }
        const producer = await prepareVideo(media, peerVp8, link.frame, abortVideo)
        if (!active) { producer.stop(); return }
        sender = producer
        controlling = control
        clearTimeout(consentTimer)
        link.json({kind:'allow', control, codec:producer.codec})
        ui.live(control)
        producer.start()
      } catch (e) {
        revoke()
        freeCapture()
        if (active) throw e
      }
    },
  }
}
