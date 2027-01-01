import { useCallback, useEffect, useState, useSyncExternalStore, type RefObject } from 'react'
import { choose, chooseMicrophone, chosen, devices, onChoice, type Device, type Kind } from '../../lib/devices'
import { inOrder, Microphone, problemOf, RATE, type Problem } from '../../lib/microphone'
import type { CableState, OtherPc, SoundDevice } from '../../lib/remote'
import type { open, News, View } from '../../lib/session'

export type Place = 'here' | 'there'

export type SoundControls = {
  /** Hides the microphone in a browser. */
  browser?: boolean
  /** The other PC says which devices it has and how loud they are. An older one does not. */
  checks: boolean
  /** Its programs can hear the microphone here. */
  hears: boolean
  /** They could, if it gets a virtual microphone, and how far that is. */
  cable: boolean
  cabling: CableState | null
  setUp: () => void
  /** Null until it has said so. */
  there: Record<Kind, SoundDevice[]> | null
  here: Record<Kind, Device[]>
  chosen: Record<Kind, string>
  choose: (place: Place, kind: Kind, id: string) => void
  /** From 0 to 100, at the moment. */
  level: (place: Place, kind: Kind) => number
  /** The person wants the programs there to hear the microphone here. */
  talks: boolean
  talk: (on: boolean) => void
  /** Why the microphone here cannot be used. */
  problem: Problem | null
  /** The other PC plays two short tones. */
  chime: () => void
  /** Somebody looks at the levels now, or not any more. */
  watch: (on: boolean) => void
}

type Around = {
  session: RefObject<ReturnType<typeof open> | null>
  otherPc: OtherPc
  /** The id keeps the choice of one PC apart from all others. */
  id: string
  view: View
  tell: (news: News) => void
  /** Somebody sees this PC, and it is connected. */
  live: boolean
  /** The person has used no other PC since. Only one at a time hears them. */
  latest: boolean
  /** A browser has no microphone for the other PC. */
  browser?: boolean
}

const kept = (kind: Kind) => () => chosen(kind)

/** Everything about the loudspeakers and microphones of both PCs. */
export function useSound({ session, otherPc, id, view, tell, live, latest, browser = false }: Around): SoundControls {
  const [watched, watch] = useState(false)
  const [here, setHere] = useState<Record<Kind, Device[]>>({ speaker: [], microphone: [] })
  const [microphone, setMicrophone] = useState<Microphone | null>(null)
  const [problem, setProblem] = useState<Problem | null>(null)
  const [plugged, setPlugged] = useState(0)
  const speakerHere = useSyncExternalStore(onChoice, kept('speaker'))
  const microphoneHere = useSyncExternalStore(onChoice, kept('microphone'))
  const { check: checks, hears, cable, cabling, talks } = view

  useEffect(() => {
    if (!watched || !live || !checks) return
    session.current?.send({ t: 'check', on: true })
    return () => session.current?.send({ t: 'check', on: false })
  }, [watched, live, checks, session])

  // It is on only while somebody looks at its level or the other PC hears it.
  const wanted = live && !browser && (watched || (talks && hears && latest))
  useEffect(() => {
    if (!wanted) return
    let over = false
    let mine: Microphone | null = null
    Microphone.open(microphoneHere, () => setPlugged(n => n + 1)).then(now => {
      if (over) return now.close()
      setMicrophone(mine = now)
      setProblem(null)
    }, error => { if (!over) setProblem(problemOf(error)) })
    return () => {
      over = true
      mine?.close()
      setMicrophone(null)
    }
  }, [wanted, microphoneHere, plugged])

  // The names are known only after the microphone was opened.
  useEffect(() => {
    if (!watched) return
    let over = false
    const look = () => void Promise.all([devices('speaker'), browser ? [] : devices('microphone')]).then(([speaker, microphone]) => {
      if (!over) setHere({ speaker, microphone })
    })
    look()
    navigator.mediaDevices?.addEventListener('devicechange', look)
    return () => {
      over = true
      navigator.mediaDevices?.removeEventListener('devicechange', look)
    }
  }, [watched, microphone])
  // Somebody plugs one in because there was none.
  useEffect(() => {
    if (!problem) return
    const again = () => setPlugged(n => n + 1)
    navigator.mediaDevices?.addEventListener('devicechange', again)
    return () => navigator.mediaDevices?.removeEventListener('devicechange', again)
  }, [problem])

  const speaks = live && latest && talks && hears && !!microphone
  useEffect(() => {
    if (!speaks || !microphone) return
    void otherPc.speak(RATE).catch(() => tell({ e: 'talk', on: false }))
    microphone.words = inOrder(otherPc.say)
    return () => {
      microphone.words = null
      void otherPc.speak(null).catch(() => {})
    }
  }, [speaks, microphone, otherPc, tell])

  return {
    browser, checks, hears, cable, cabling, talks, here, watch,
    // An automatic start says nothing until somebody opens the panel.
    problem: watched ? problem : null,
    there: view.devices,
    chosen: { speaker: speakerHere, microphone: microphoneHere },
    choose: useCallback((place, kind, id) => {
      if (place === 'here') choose(kind, id)
      else session.current?.send({ t: 'choose', kind, id })
    }, [session]),
    level: useCallback((place, kind) => {
      if (place === 'here' && kind === 'microphone') return microphone?.level() ?? 0
      return session.current?.level(place, kind) ?? 0
    }, [microphone, session]),
    talk: useCallback((on: boolean) => {
      chooseMicrophone(id, on)
      tell({ e: 'talk', on })
    }, [id, tell]),
    setUp: useCallback(() => {
      tell({ e: 'message', message: { t: 'cable', state: 'working' } })
      session.current?.send({ t: 'cable' })
    }, [session, tell]),
    chime: useCallback(() => session.current?.send({ t: 'chime' }), [session]),
  }
}
