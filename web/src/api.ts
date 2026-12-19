import { useCallback, useEffect, useRef, useState } from 'react'

export const sides = { left: '左侧', right: '右侧', up: '上方', down: '下方' }
export type Side = keyof typeof sides
export const directions = Object.keys(sides) as Side[]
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
export type Status = {
  mode: Mode
  local: Device
  devices: Device[]
  addresses: string[]
  hosts: string[]
  role: 'host' | 'idle' | 'receiver'
  address: string
  locator?: string | null
  ready: boolean
  focus: { mouse: string; keyboard: string; split: boolean }
  problem: string
  invite: Side | ''
  remaining: number
  pair: { peer: Device; code: string; side: Side; approved: boolean } | null
  controller?: Device
}
export type Command = {
  action: string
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
  const sending = useRef(false)
  const send: Send = useCallback(async (c) => {
    if (sending.current) return false
    sending.current = true
    version.current++
    setError('')
    try {
      const result = await request(c)
      setState(result)
      if (c.action === 'quit') setOffline('Omni Arrow 已退出，可以关闭此页面。')
      return true
    } catch (e) {
      setError(e instanceof Error ? e.message : '操作未完成，请重试')
      return false
    } finally {
      sending.current = false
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
            setState(result)
            setOffline('')
          }
        } catch (err) {
          if (!closed && v === version.current)
            setOffline(
              (prev) =>
                prev ||
                (err instanceof TypeError
                  ? '控制台已断开，请从本机重新打开 Omni Arrow。'
                  : String(err)),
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
