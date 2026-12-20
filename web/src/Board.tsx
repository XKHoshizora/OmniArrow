import { type PointerEvent, useEffect, useRef, useState } from 'react'
import {
  ChevronDown,
  CirclePlus,
  Keyboard,
  Laptop,
  Monitor,
  Mouse,
  Pin,
  PinOff,
  Undo2,
} from 'lucide-react'
import { t } from './i18n'
import {
  directions,
  sideLabel,
  type Device,
  type Props,
  type Side,
  type Status,
  type Point,
} from './api'

type BoardProps = Props & { add: (side: Side) => void; inspect: (id: string) => void }
type Drag = { id: string; at: Point }
const unit = 1000
function adjacent(a: Point, b: Point) {
  const dx = Math.abs(a.x - b.x),
    dy = Math.abs(a.y - b.y)
  return Math.max(dx, dy) === unit && Math.min(dx, dy) < unit
}
function step(p: Point, side: Side) {
  return {
    x: p.x + (side === 'right' ? unit : side === 'left' ? -unit : 0),
    y: p.y + (side === 'down' ? unit : side === 'up' ? -unit : 0),
  }
}

export function ReceiverBoard({ s }: { s: Status }) {
  const offset = s.receiver_offset
  if (!s.controller || !offset) return null
  const span = Math.max(unit, Math.abs(offset.x), Math.abs(offset.y))
  const dx = (25 * offset.x) / span
  const dy = (25 * offset.y) / span
  return (
    <div className="board receiver-board" aria-label={t('board_area')}>
      <svg className="links" aria-hidden>
        <line
          x1={50 - dx + '%'}
          y1={50 - dy + '%'}
          x2={50 + dx + '%'}
          y2={50 + dy + '%'}
          className={adjacent({ x: 0, y: 0 }, offset) ? 'live' : ''}
        />
      </svg>
      {[s.controller, s.local].map((d, index) => {
        const sign = index ? 1 : -1
        return (
          <div
            key={d.id}
            className="slot"
            style={{ left: 50 + sign * dx + '%', top: 50 + sign * dy + '%' }}
          >
            <div className={index ? 'screen local' : 'screen peer'}>
              <Display d={d} s={s} />
            </div>
          </div>
        )
      })}
    </div>
  )
}

function Display({ d, s }: { d: Device; s: Status }) {
  const local = d.id === 'local'
  const Icon = d.os === 'macOS' ? Laptop : Monitor
  return (
    <>
      <span className="tile-head">
        <Icon className="display-icon" aria-hidden />
        {local ? (
          <span className="self">{t('local')}</span>
        ) : (
          <span
            className={'dot ' + (d.online ? 'on' : '')}
            aria-label={d.online ? t('online') : t('offline')}
          />
        )}
      </span>
      <span className="tile-name" dir="auto">
        {d.name}
      </span>
      {local && (
        <span className="local-addr">{s.role === 'host' ? s.address : s.addresses[0]}</span>
      )}
      <span className="tile-foot">
        <span className="spec">
          {d.os}
          {d.w > 0 && (
            <span>
              {' '}
              · {d.w} × {d.h}
            </span>
          )}
        </span>
        <span className="inputs">
          {s.focus.mouse === d.id && <Mouse aria-label={t('mouse')} />}
          {s.focus.keyboard === d.id && (
            <Keyboard className="keyboard-icon" aria-label={t('keyboard')} />
          )}
        </span>
      </span>
    </>
  )
}

export function Board({ s, send, add, inspect }: BoardProps) {
  const board = useRef<HTMLDivElement>(null)
  const start = useRef<{ x: number; y: number; dragged: boolean; at: Point } | null>(null)
  const [drag, setDrag] = useState<Drag>()
  const [area, resize] = useState({ width: 760, height: 437 })
  useEffect(() => {
    const observer = new ResizeObserver(([entry]) =>
      resize({ width: entry.contentRect.width, height: entry.contentRect.height }),
    )
    observer.observe(board.current!)
    return () => observer.disconnect()
  }, [])
  const devices = [s.local, ...s.devices]
  const home = s.positions.local
  const points = Object.values(s.positions)
  const tall = points.some((p) => p.y !== home.y)
  function axis(key: 'x' | 'y', available: number, maximum: number) {
    const low = Math.min(...points.map((p) => p[key])) / unit
    const high = Math.max(...points.map((p) => p[key])) / unit
    const span = Math.max(3, high - low + 1)
    const pitch = Math.min(maximum, (available - 8) / span)
    const origin = Math.min(
      available - (high + 0.5) * pitch - 4,
      Math.max(available / 2, 4 + (0.5 - low) * pitch),
    )
    return { pitch, origin }
  }
  const X = axis('x', area.width, 308),
    Y = axis('y', area.height, 184)
  const center = (p: Point) => ({
    x: X.origin + (p.x / unit) * X.pitch,
    y: Y.origin + (p.y / unit) * Y.pitch,
  })
  const small = X.pitch < 185 || Y.pitch < 125
  const coords = (d: Device) => (drag?.id === d.id ? drag.at : s.positions[d.id])
  function cancel() {
    if (start.current) start.current.dragged = true
    setDrag(undefined)
  }
  function begin(e: PointerEvent<HTMLButtonElement>, d: Device) {
    if (e.button !== 0 || !e.isPrimary) return
    e.currentTarget.setPointerCapture(e.pointerId)
    start.current = { x: e.clientX, y: e.clientY, dragged: false, at: s.positions[d.id] }
  }
  function destination(e: PointerEvent<HTMLButtonElement>, d: Device) {
    const a = start.current
    if (!a || !e.currentTarget.hasPointerCapture(e.pointerId)) return
    const dx = e.clientX - a.x,
      dy = e.clientY - a.y
    if (!a.dragged && Math.hypot(dx, dy) < 5) return
    a.dragged = true
    const r = board.current!.getBoundingClientRect()
    if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)
      return
    const raw = {
      x: a.at.x + Math.round((dx * unit) / X.pitch),
      y: a.at.y + Math.round((dy * unit) / Y.pitch),
    }
    const side = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('.vacant')
      ?.dataset.side as Side | undefined
    return side && d.id !== 'local' ? step(home, side) : raw
  }
  function move(e: PointerEvent<HTMLButtonElement>, d: Device) {
    const at = destination(e, d)
    if (!at) return
    // Preview the nearest edge. Rust validates the actual drop and resolves swaps.
    for (const other of devices) {
      if (other.id === d.id) continue
      const p = s.positions[other.id]
      const dx = at.x - p.x,
        dy = at.y - p.y
      if (Math.abs(Math.abs(dx) - unit) <= 240 && Math.abs(dy) < unit) {
        at.x = p.x + Math.sign(dx) * unit
        if (Math.abs(dy) <= 125) at.y = p.y
      } else if (Math.abs(Math.abs(dy) - unit) <= 240 && Math.abs(dx) < unit) {
        at.y = p.y + Math.sign(dy) * unit
        if (Math.abs(dx) <= 125) at.x = p.x
      }
    }
    setDrag({ id: d.id, at })
  }
  function drop(e: PointerEvent<HTMLButtonElement>, d: Device) {
    const position = destination(e, d)
    if (position) send({ action: 'layout', id: d.id, position })
    setDrag(undefined)
  }
  const card = (p: Point, local: boolean) => {
    const c = center(p)
    return {
      left: c.x,
      top: c.y,
      width: X.pitch * (local ? 0.91 : 0.82),
      height: Math.min(local ? 160 : 136, Y.pitch * (local ? 0.91 : 0.82)),
    }
  }
  const custom =
    home.x !== 0 ||
    home.y !== 0 ||
    s.devices.some((d) => {
      const p = step(home, d.side),
        actual = s.positions[d.id]
      return p.x !== actual.x || p.y !== actual.y
    })
  return (
    <div
      ref={board}
      className={
        'board' +
        (tall ? ' tall' : '') +
        (small ? ' compact' : '') +
        (X.pitch < 125 || Y.pitch < 90 ? ' miniature' : '')
      }
      aria-label={t('board_area')}
    >
      <svg className="links" aria-hidden>
        {devices.flatMap((a, i) =>
          devices.slice(i + 1).map((b) => {
            if (!adjacent(coords(a), coords(b))) return null
            const from = center(coords(a)),
              to = center(coords(b))
            const online = (a.id === 'local' || a.online) && b.online
            return (
              <line
                key={a.id + '-' + b.id}
                x1={from.x}
                y1={from.y}
                x2={to.x}
                y2={to.y}
                className={online ? 'live' : ''}
              />
            )
          }),
        )}
      </svg>
      {directions.map((side) => {
        const p = step(home, side),
          pos = center(p)
        if (points.some((q) => Math.max(Math.abs(p.x - q.x), Math.abs(p.y - q.y)) < unit))
          return null
        if (Math.min(pos.x, area.width - pos.x, pos.y, area.height - pos.y) < 28) return null
        return (
          <div
            key={side}
            className={'slot vacant ' + side}
            data-side={side}
            style={{ left: pos.x, top: pos.y }}
          >
            <button
              className="empty"
              aria-label={t('place_device', sideLabel(side))}
              title={t('place_device', sideLabel(side))}
              onClick={() => add(side)}
            >
              <CirclePlus />
            </button>
          </div>
        )
      })}
      {devices.map((d) => {
        const local = d.id === 'local',
          moving = d.id === drag?.id
        return (
          <div
            key={d.id}
            className={'slot filled ' + (local ? 'home' : d.side) + (moving ? ' dragging' : '')}
            style={card(coords(d), local)}
          >
            <button
              className={
                'screen ' +
                (local ? 'local' : 'peer') +
                (moving ? ' moving' : '') +
                (!local && !d.online ? ' offline' : '')
              }
              title={local ? t('local_settings') : t('drag_tip', d.name, d.w, d.h)}
              onPointerDown={(e) => begin(e, d)}
              onPointerMove={(e) => move(e, d)}
              onPointerUp={(e) => drop(e, d)}
              onPointerCancel={cancel}
              onKeyDown={(e) => {
                if (e.key === 'Escape' && drag) {
                  if (start.current) start.current = null
                  setDrag(undefined)
                }
              }}
              onClick={(e) => {
                if (!e.detail || start.current?.dragged === false) inspect(d.id)
                start.current = null
              }}
            >
              <Display d={d} s={s} />
            </button>
          </div>
        )
      })}
      {custom && (
        <button
          className="reset-layout icon"
          title={t('reset_layout')}
          aria-label={t('reset_layout')}
          onClick={() => send({ action: 'resetLayout' })}
        >
          <Undo2 />
        </button>
      )}
    </div>
  )
}

export function Inputs({ s, send }: Props) {
  const enabled = s.role === 'host' && s.ready
  const pinned = s.focus.split
  const modes = [
    ['smart', t('smart'), t('smart_explain')],
    ['click', t('click'), t('click_explain')],
    ['always', t('always'), t('always_explain')],
  ] as const
  const keyboard = [s.local, ...s.devices].find((d) => d.id === s.focus.keyboard)?.name
  return (
    <section className="controls">
      <div className="section-row">
        <h2>{t('inputs')}</h2>
        <div className="segmented modes" role="group" aria-label={t('follow')}>
          {modes.map(([mode, title, description]) => (
            <button
              key={mode}
              title={description}
              aria-pressed={s.mode === mode}
              onClick={() => send({ action: 'mode', mode })}
            >
              {title}
            </button>
          ))}
        </div>
        {enabled && (
          <button
            className="pin"
            aria-pressed={pinned}
            title={t('pin_help')}
            onClick={() => send({ action: 'split', split: !pinned })}
          >
            {pinned ? <PinOff /> : <Pin />}
            {pinned ? t('unpin') : t('pin')}
            <kbd>F11</kbd>
          </button>
        )}
      </div>
      {(pinned || s.focus.keyboard !== s.focus.mouse) && (
        <p className="focus-note" role="status">
          {t(pinned ? 'key_pinned' : 'key_waiting', keyboard ?? t('not_connected'))}
        </p>
      )}
      <div className="targets">
        {(['mouse', 'keyboard'] as const).map((which) => {
          const name = t(which)
          const Icon = which === 'mouse' ? Mouse : Keyboard
          return (
            <div className="target" key={which}>
              <span>
                <Icon />
                {name}
              </span>
              <DeviceMenu
                name={name}
                enabled={enabled}
                value={s.focus[which]}
                devices={[s.local, ...s.devices]}
                choose={(id) => send({ action: 'target', which, id })}
              />
            </div>
          )
        })}
      </div>
    </section>
  )
}
function DeviceMenu({
  name,
  enabled,
  value,
  devices,
  choose,
}: {
  name: string
  enabled: boolean
  value: string
  devices: Device[]
  choose: (id: string) => void
}) {
  const [open, show] = useState(false)
  const trigger = useRef<HTMLButtonElement>(null)
  return (
    <div
      className="picker"
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) show(false)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          show(false)
          trigger.current?.focus()
        }
      }}
    >
      <button
        ref={trigger}
        type="button"
        aria-label={name}
        aria-expanded={open}
        title={name === t('keyboard') ? t('pick_key') : t('pick_mouse')}
        disabled={!enabled}
        value={value}
        onClick={() => show(!open)}
      >
        <span>{devices.find((d) => d.id === value)?.name}</span>
        <ChevronDown className="chevron" />
      </button>
      {open && (
        <div className="picker-options">
          {devices.map((d) => (
            <button
              type="button"
              disabled={!d.online}
              aria-pressed={value === d.id}
              key={d.id}
              onClick={() => {
                show(false)
                choose(d.id)
                trigger.current?.focus()
              }}
            >
              {d.name}
              {d.online ? '' : ' · ' + t('offline')}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}
