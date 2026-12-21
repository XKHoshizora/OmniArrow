import { type CSSProperties, useEffect, useRef } from 'react'
import type { Cable, Point, Status, Traffic } from './api'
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

// A crossing between two receivers isn't a direct network connection.
export function directions(t: Traffic | undefined, host: boolean, outbound: boolean) {
  if (!t) return []
  return [
    { key: 'input', active: t.input, forward: outbound === host },
    { key: 'sent', active: t.sent, forward: outbound },
    { key: 'received', active: t.received, forward: !outbound },
  ].filter((item) => item.active)
}

function Transfers({
  status,
  link,
  d,
  span,
}: Pick<WireProps, 'status' | 'link'> & { d: string; span: number }) {
  const outbound = link.a === 'local'
  if (outbound === (link.b === 'local')) return null
  const t = status.traffic?.[outbound ? link.b : link.a]
  // Every arrow advances one pitch per cycle. Its neighbour takes over at
  // the same point and velocity, with fading only at the device edges.
  const count = Math.min(24, Math.ceil(span / 94))
  return directions(t, status.role === 'host', outbound).map(({ key, forward }) => {
    const picture = key !== 'input'
    const sign = forward ? 1 : -1
    return (
      <g
        key={key}
        className={picture ? 'pictures' : 'input'}
        data-flow={key}
        data-forward={forward}
      >
        {Array.from({ length: count }, (_, i) => (
          <g
            key={i}
            className="transfer"
            style={
              {
                offsetPath: `path("${d}")`,
                offsetDistance: `${(100 * (i + 0.5)) / count}%`,
                '--start': `${(100 * i) / count}%`,
                '--end': `${(100 * (i + 1)) / count}%`,
                '--entry': i === 0 ? 0 : 1,
                '--exit': i === count - 1 ? 0 : 1,
                animationDirection: forward ? 'normal' : 'reverse',
              } as CSSProperties
            }
          >
            <path
              transform={`translate(0 ${picture ? sign * 10 : 0}) scale(${sign} 1)`}
              d={picture ? 'M-4 -3l3 3-3 3 M1 -3l3 3-3 3' : 'M-1.5 -3l3 3-3 3'}
            />
          </g>
        ))}
      </g>
    )
  })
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
  const repeats = editing ? span / 70 : Math.ceil(span / 80)
  const pairs = Math.round(span / 168)
  const pattern = !editing && status.link_effect === 'breathe' ? pairs : repeats
  const pathLength = 100 * Math.max(1, pattern)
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
        { strokeDashoffset: '0', strokeOpacity: 0 },
        { strokeOpacity: 1, offset: 0.18 },
        { strokeOpacity: 1, offset: 0.82 },
        { strokeDashoffset: '-100', strokeOpacity: 0 },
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
    <g className={'wire ' + status.link_effect + (lit ? ' lit' : '') + (quiet ? ' quiet' : '')}>
      {style === 'proposed' && <path d={d} className="lane" />}
      <path d={d} className={style} />
      {live && !pending && span > 8 && (
        <>
          {!editing && status.link_effect === 'traffic' ? (
            <Transfers status={status} link={link} d={d} span={span} />
          ) : (
            <>
              <path className="signal" d={d} pathLength={pathLength} />
              <path className="crest" d={d} pathLength={pathLength} />
            </>
          )}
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
