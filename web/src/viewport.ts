import { useEffect, useRef, useState } from 'react'
import { type Cable, type Plan, type Point, type Side, previewPlacement } from './api'

export const unit = 1000
export const opposite: Record<Side, Side> = { left: 'right', right: 'left', up: 'down', down: 'up' }
export const vector: Record<Side, Point> = {
  left: { x: -1, y: 0 },
  right: { x: 1, y: 0 },
  up: { x: 0, y: -1 },
  down: { x: 0, y: 1 },
}
type Area = { width: number; height: number }
export type View = Point & { scale: number }

export function translated(p: Point, by: Point, factor = 1) {
  return { x: p.x + by.x * factor, y: p.y + by.y * factor }
}
export function zoom(view: View, anchor: Point, scale: number): View {
  return { ...translated(anchor, translated(view, anchor, -1), scale / view.scale), scale }
}

// The viewport is ephemeral. Only logical positions, never CSS pixels or
// magnification, go to the host when a gesture commits.
export function geometry(area: Area, positions: Plan['positions'], manual?: View) {
  const points = Object.values(positions)
  const width = Math.max(1, area.width),
    height = Math.max(1, area.height - 52)
  const pitch = {
    x: Math.min(308, Math.max(80, (width - 8) / 3)),
    y: Math.min(184, Math.max(60, (height - 8) / 3)),
  }
  const bounds = (axis: 'x' | 'y') => {
    const values = points.map((p) => p[axis] / unit)
    const lo = Math.min(...values) - 0.5,
      hi = Math.max(...values) + 0.5
    const room = axis === 'x' ? width : height
    return {
      fit: (room - 8) / (pitch[axis] * (hi - lo)),
      origin: (scale: number) =>
        Math.min(
          room - 4 - hi * pitch[axis] * scale,
          Math.max(room / 2, 4 - lo * pitch[axis] * scale),
        ),
    }
  }
  const x = bounds('x'),
    y = bounds('y')
  const scale = Math.max(0.00001, Math.min(1, x.fit, y.fit))
  const fit = { x: x.origin(scale), y: y.origin(scale), scale }
  const view = manual ?? fit
  const step = { x: pitch.x * view.scale, y: pitch.y * view.scale }
  const center = (p: Point) => translated(view, { x: p.x * step.x, y: p.y * step.y }, 1 / unit)
  const card = (p: Point, local: boolean) => {
    const at = center(p)
    return {
      left: at.x,
      top: at.y,
      width: step.x * (local ? 0.91 : 0.82),
      height: Math.min(local ? 160 : 136, pitch.y * (local ? 0.91 : 0.82)) * view.scale,
    }
  }
  function endpoint(link: Cable, reverse: boolean, map: Plan['positions']) {
    const id = reverse ? link.b : link.a
    const side = reverse ? opposite[link.side] : link.side
    const tile = card(map[id], id === 'local')
    const [a, b] = reverse ? link.end : link.start
    const { x, y } = vector[side]
    // At very low zoom a fixed five-pixel offset would reverse the path.
    const gap = Math.min(5, (x ? step.x : step.y) * 0.04)
    const edge = (fraction: number) => ({
      x: tile.left + tile.width * (x ? x * 0.5 : fraction - 0.5) + x * gap,
      y: tile.top + tile.height * (y ? y * 0.5 : fraction - 0.5) + y * gap,
    })
    return {
      ...edge((a + b) / 20000),
      start: edge(a / 10000),
      end: edge(b / 10000),
    }
  }
  return {
    width,
    height,
    view,
    fit,
    step,
    center,
    card,
    endpoint,
    min: Math.min(0.25, scale),
    mid: { x: width / 2, y: height / 2 },
  }
}

// No duplicate routing algorithm in TypeScript. Show the raw card immediately,
// then the snapped plan from the same Rust engine used by the native editor.
// Keep at most one local request in flight and discard obsolete drag sessions.
export type Proposal = { id: string; at: Point }
export function usePlacement() {
  const [proposal, show] = useState<{ for: Proposal; plan: Plan | null; lastValid?: Plan }>()
  const pending = useRef<Proposal | undefined>(undefined)
  const inFlight = useRef<AbortController | undefined>(undefined)
  function cancel() {
    pending.current = undefined
    inFlight.current?.abort()
    inFlight.current = undefined
  }
  useEffect(() => cancel, [])
  async function flush() {
    const forPoint = pending.current
    if (!forPoint || inFlight.current) return
    const work = new AbortController()
    pending.current = undefined
    inFlight.current = work
    try {
      const plan = await previewPlacement(
        forPoint.id,
        forPoint.at,
        AbortSignal.any([work.signal, AbortSignal.timeout(1000)]),
      )
      if (!work.signal.aborted)
        show((before) => ({
          for: forPoint,
          plan,
          lastValid: plan ?? before?.lastValid,
        }))
    } catch {
      // A lost preview should not turn into a delayed drop.
    } finally {
      if (inFlight.current === work) {
        inFlight.current = undefined
        void flush()
      }
    }
  }
  return {
    proposal,
    preview: (p: Proposal) => {
      pending.current = p
      void flush()
    },
    clear: () => {
      cancel()
      show(undefined)
    },
  }
}
