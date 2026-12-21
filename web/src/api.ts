import { useCallback, useEffect, useRef, useState } from 'react'

import { t, setLocale, type Locale, type Language } from './i18n'
export const directions = ['left', 'right', 'up', 'down'] as const
export type Side = (typeof directions)[number]
export const sideLabel = (side: Side) => t(side)
export type Device = {
  id: string
  name: string
  os: string
  w: number
  h: number
  side: Side
  online: boolean
}
export type Mode = 'smart' | 'click' | 'always'
export type LinkEffect = 'breathe' | 'static' | 'traffic'
export type Traffic = { input: boolean; sent: boolean; received: boolean }
export type Point = { x: number; y: number }
export type Cable = {
  a: string
  b: string
  side: Side
  start: [number, number]
  end: [number, number]
}
export type Plan = { positions: Record<string, Point>; links: Cable[] }
export type Status = Plan & {
  paused?: string[]
  can_undo: boolean
  can_redo: boolean
  custom_layout: boolean
  receiver_paused: boolean
  locale: Locale
  language: Language
  link_effect: LinkEffect
  traffic?: Record<string, Traffic>
  mode: Mode
  local: Device
  devices: Device[]
  addresses: string[]
  hosts: string[]
  role: 'host' | 'idle' | 'receiver'
  address: string
  locator?: string | null
  ready: boolean
  reconnecting: boolean
  host_paused: boolean
  retry: boolean
  recent_host: string | null
  focus: { mouse: string; keyboard: string; split: boolean }
  problem: string
  invite: Side | ''
  remaining: number
  pair: { peer: Device; code: string; side: Side; approved: boolean; upgrading: boolean } | null
  controller?: Device
  receiver_offset?: Point | null
}
export type Command = {
  action: string
  retry?: boolean
  position?: Point
  language?: Language
  link_effect?: LinkEffect
  mode?: Mode
  addr?: string
  name?: string
  id?: string
  code?: string
  side?: Side
  which?: string
  split?: boolean
}
export type Send = (c: Command) => Promise<boolean>
export type Props = { s: Status; send: Send }

const token = location.hash.slice(1) || sessionStorage.getItem('oa.v1')
if (location.hash) {
  sessionStorage.setItem('oa.v1', token ?? '')
  history.replaceState(null, '', location.pathname)
}

export async function previewPlacement(
  id: string,
  position: Point,
  signal: AbortSignal,
): Promise<Plan | null> {
  const result = await fetch('/api/placement', {
    method: 'POST',
    body: JSON.stringify({ id, position }),
    headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + token },
    signal,
  })
  if (!result.ok) throw new Error(t('try_again'))
  return result.json()
}

async function request(c?: Command): Promise<Status> {
  const res = await fetch(c ? '/api/action' : '/api/state', {
    method: c ? 'POST' : 'GET',
    body: c ? JSON.stringify(c) : undefined,
    headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + token },
    signal: AbortSignal.timeout(7000),
  })
  if (!res.ok) throw new Error((await res.text()).trim())
  return res.json()
}

export function useConsole() {
  const [state, setState] = useState<Status>()
  const [error, setError] = useState('')
  const [offline, setOffline] = useState('')
  const version = useRef(0)
  // A click can arrive before the previous command's response, especially
  // after a layout or preferences write. Preserve distinct actions in order,
  // coalescing only an identical consecutive submission. Keep polls out until
  // the tail has finished so they cannot undo a more recent selection.
  const sending = useRef<{ key: string; done: Promise<boolean> } | null>(null)
  const send: Send = useCallback(async (c) => {
    const previous = sending.current
    const key = JSON.stringify(c)
    if (previous?.key === key) return false
    version.current++
    setError('')
    const done = (async () => {
      if (previous) await previous.done
      try {
        const result = await request(c)
        setLocale(result.locale)
        setState(result)
        if (c.action === 'quit') setOffline(t('console_closed'))
        return true
      } catch (e) {
        setError(e instanceof Error ? e.message : t('try_again'))
        return false
      }
    })()
    sending.current = { key, done }
    try {
      return await done
    } finally {
      if (sending.current?.done === done) sending.current = null
    }
  }, [])
  useEffect(() => {
    let closed = false,
      timer: number
    async function poll() {
      const v = version.current
      if (!sending.current) {
        try {
          const result = await request()
          if (!closed && v === version.current) {
            setLocale(result.locale)
            setState(result)
            setOffline('')
          }
        } catch (err) {
          if (!closed && v === version.current)
            setOffline(
              (prev) => prev || (err instanceof TypeError ? t('console_lost') : String(err)),
            )
        }
      }
      if (!closed) timer = window.setTimeout(poll, document.hidden ? 1800 : 550)
    }
    poll()
    return () => {
      closed = true
      clearTimeout(timer)
    }
  }, [])
  return { s: state, send, error, offline, clear: () => setError('') }
}
