import { useEffect, useRef } from 'react'
import type { Cable, Point, Status } from './api'
import { vector } from './viewport'

type Port = Point & { start: Point; end: Point }
type WireProps = {
  link: Pick<Cable, 'a' | 'b' | 'side'>
  from: Port
  to: Port
  status: Status
  live: boolean
  editing?: boolean
  pending?: boolean
  quiet?: boolean
}

export function Wire({ link, from, to, status, live, editing, pending, quiet }: WireProps) {
  const marker = useRef<SVGGElement>(null)
  const focus = status.focus
  const last = useRef(focus)
  const { x, y } = vector[link.side]
  const dx = to.x - from.x,
    dy = to.y - from.y
  const arm = (dx * x + dy * y) * 0.46
  const d = [
    'M',
    from.x,
    from.y,
    'C',
    from.x + x * arm,
    from.y + y * arm,
    to.x - x * arm,
    to.y - y * arm,
    to.x,
    to.y,
  ].join(' ')
  const span = Math.hypot(dx, dy)
  // Let a new crest enter through a port as the path grows. Rounding the
  // repeat count mid-drag would move every highlight at the same time.
  const repeats = Math.max(1, editing ? span / 70 : Math.ceil(span / 80))
  const style = !live ? 'inactive' : pending ? 'pending' : editing ? 'proposed' : 'live'
  const lit = [link.a, link.b].some((id) => focus.mouse === id || focus.keyboard === id)

  useEffect(() => {
    const before = last.current
    last.current = focus
    const el = marker.current
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)')
    if (
      !el ||
      quiet ||
      editing ||
      !live ||
      document.hidden ||
      reduced.matches ||
      document.querySelector('[role="dialog"],dialog[open]')
    )
      return
    const moved = (from: string, to: string) =>
      (before.mouse === from && focus.mouse === to) ||
      (before.keyboard === from && focus.keyboard === to)
    const direction = moved(link.a, link.b) ? 1 : moved(link.b, link.a) ? -1 : 0
    if (!direction) return
    el.dataset.active = ''
    const pulse = el.animate(
      [
        { strokeDashoffset: '0', opacity: 0 },
        { opacity: 1, offset: 0.18 },
        { opacity: 1, offset: 0.82 },
        { strokeDashoffset: '-100', opacity: 0 },
      ],
      { duration: 430, easing: 'ease-in-out', direction: direction > 0 ? 'normal' : 'reverse' },
    )
    const done = () => {
      delete el.dataset.active
      document.removeEventListener('visibilitychange', cancel)
      reduced.removeEventListener('change', cancel)
    }
    const cancel = () => {
      pulse.cancel()
      done()
    }
    pulse.onfinish = done
    document.addEventListener('visibilitychange', cancel)
    reduced.addEventListener('change', cancel)
    return cancel
  }, [focus.mouse, focus.keyboard, link.a, link.b, quiet, editing, live])

  return (
    <g className={'wire' + (lit ? ' lit' : '') + (quiet ? ' quiet' : '')}>
      {style === 'proposed' && <path d={d} className="lane" />}
      <path d={d} className={style} />
      {live && !pending && span > 8 && (
        <>
          <path className="signal" d={d} pathLength={100 * repeats} />
          <path className="crest" d={d} pathLength={100 * repeats} />
          {!editing && (
            <g className="handoff" ref={marker}>
              <path d={d} pathLength="100" stroke="white" strokeWidth="10" />
              <path d={d} pathLength="100" strokeWidth="7.4" />
            </g>
          )}
        </>
      )}
      {editing &&
        !pending &&
        [from, to].map((port, i) => (
          <g key={i}>
            <path
              className="entry"
              d={['M', port.start.x, port.start.y, 'L', port.end.x, port.end.y].join(' ')}
            />
            {span > 3 && <circle cx={port.x} cy={port.y} r={Math.min(3.6, span * 0.27)} />}
          </g>
        ))}
    </g>
  )
}
