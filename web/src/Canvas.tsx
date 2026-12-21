import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type PointerEvent,
  type KeyboardEvent,
} from 'react'
import {
  CirclePlus,
  Grid2x2,
  LocateFixed,
  Minus,
  Move,
  Pause,
  Play,
  Plus,
  Redo2,
  Scan,
  Undo2,
  Unlink,
} from 'lucide-react'
import { directions, sideLabel, type Device, type Point, type Props, type Side } from './api'
import { Display } from './Board'
import { t } from './i18n'
import {
  geometry,
  opposite,
  translated,
  unit,
  usePlacement,
  vector,
  zoom,
  type Proposal,
  type View,
} from './viewport'

type BoardProps = Props & { add: (s: Side) => void; inspect: (id: string) => void }
type Grip = {
  pointer: number
  start: Point
  view: View
  id?: string
  device?: Point
  dragged: boolean
}
function inside(p: Point, w: number, h: number) {
  return p.x >= 0 && p.x <= w && p.y >= 0 && p.y <= h
}
const overlaps = (a: Point, b: Point) => Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y)) < unit
const arrows: Record<string, Side> = {
  ArrowRight: 'right',
  ArrowLeft: 'left',
  ArrowUp: 'up',
  ArrowDown: 'down',
}

export function Board({ s, send, add, inspect }: BoardProps) {
  const board = useRef<HTMLDivElement>(null)
  const menuEl = useRef<HTMLDivElement>(null)
  const grip = useRef<Grip | undefined>(undefined)
  const blockClick = useRef(false)
  const [manual, setView] = useState<View>()
  const [menu, setMenu] = useState<string>()
  const [panning, pan] = useState(false)
  const [drag, setDrag] = useState<Proposal>()
  const { proposal, preview, clear } = usePlacement()
  const [area, resize] = useState({ width: 760, height: 437 })
  const geo = geometry(area, s.positions, manual)
  const { view, center, mid, step } = geo
  const devices = [s.local, ...s.devices]
  const active = (id: string) =>
    id === 'local' || (!!s.devices.find((d) => d.id === id)?.online && !s.paused?.includes(id))
  const selected = s.devices.find((d) => d.id === menu)
  const disabled = !!menu && !!s.paused?.includes(menu)
  const key = devices.map((d) => d.id).join(':')
  function cancel() {
    if (grip.current) blockClick.current = true
    grip.current = undefined
    clear()
    setDrag(undefined)
    pan(false)
    setMenu(undefined)
  }
  useLayoutEffect(() => {
    const el = board.current!
    const observer = new ResizeObserver(([entry]) => {
      cancel()
      resize({ width: entry.contentRect.width, height: entry.contentRect.height })
      setView(undefined)
    })
    observer.observe(el)
    window.addEventListener('blur', cancel)
    return () => {
      observer.disconnect()
      window.removeEventListener('blur', cancel)
    }
  }, [key])
  useLayoutEffect(() => {
    if (!menu) return
    menuEl.current?.querySelector('button')?.focus({ preventScroll: true })
    function close(event: globalThis.PointerEvent) {
      if (!menuEl.current?.contains(event.target as Node)) setMenu(undefined)
    }
    document.addEventListener('pointerdown', close, true)
    return () => document.removeEventListener('pointerdown', close, true)
  }, [menu])
  function magnify(scale: number, anchor = mid) {
    setView(zoom(view, anchor, Math.max(geo.min, Math.min(2.5, scale))))
  }
  useEffect(() => {
    const el = board.current!
    function wheel(e: WheelEvent) {
      if (grip.current || menu || !e.deltaY) return
      e.preventDefault()
      const r = el.getBoundingClientRect()
      const factor = e.deltaMode === 0 ? 1 : 16
      const change = Math.max(-180, Math.min(180, e.deltaY * factor))
      const multiplier = Math.exp(-change * (e.ctrlKey ? 0.008 : 0.0028))
      const point = { x: e.clientX - r.left, y: e.clientY - r.top }
      setView((old) => {
        const v = old ?? geo.fit
        return zoom(v, point, Math.min(2.5, Math.max(geo.min, v.scale * multiplier)))
      })
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  }, [area, s.positions, menu])
  function begin(e: PointerEvent<HTMLDivElement>) {
    if (!e.isPrimary || grip.current) return
    blockClick.current = false
    const target = (e.target as Element).closest('button')
    const id = target?.dataset.screen
    if (e.button !== 1 && (e.button !== 0 || (target && !id))) return
    if (menuEl.current?.contains(e.target as Node)) return
    const panOnly = e.button === 1 || !id
    if (panOnly) {
      e.preventDefault()
      e.currentTarget.focus({ preventScroll: true })
    }
    const holder = panOnly ? e.currentTarget : target!
    holder.setPointerCapture(e.pointerId)
    grip.current = {
      pointer: e.pointerId,
      start: { x: e.clientX, y: e.clientY },
      view,
      dragged: false,
      ...(!panOnly && id ? { id, device: s.positions[id] } : {}),
    }
  }
  function move(e: PointerEvent<HTMLDivElement>) {
    const g = grip.current
    if (!g || g.pointer !== e.pointerId) return
    const delta = { x: e.clientX - g.start.x, y: e.clientY - g.start.y }
    if (!g.dragged && Math.hypot(delta.x, delta.y) < 5) return
    g.dragged = blockClick.current = true
    if (!g.id || !g.device) {
      pan(true)
      setView({ ...g.view, ...translated(g.view, delta) })
      return
    }
    const rect = board.current!.getBoundingClientRect()
    if (!inside({ x: e.clientX - rect.left, y: e.clientY - rect.top }, geo.width, geo.height)) {
      setDrag(undefined)
      clear()
      return
    }
    const raw = {
      x: g.device.x + Math.round((delta.x * unit) / step.x),
      y: g.device.y + Math.round((delta.y * unit) / step.y),
    }
    const side = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('.vacant')
      ?.dataset.side as Side | undefined
    return {
      id: g.id,
      at: side && g.id !== 'local' ? translated(s.positions.local, vector[side], unit) : raw,
    }
  }
  function onMove(e: PointerEvent<HTMLDivElement>) {
    const p = move(e)
    if (p) {
      setDrag(p)
      preview(p)
    }
  }
  function end(e: PointerEvent<HTMLDivElement>) {
    if (grip.current?.pointer !== e.pointerId) return
    const p = move(e)
    grip.current = undefined
    pan(false)
    clear()
    setDrag(undefined)
    if (p && !(invalid && drag && drag.id === p.id && drag.at.x === p.at.x && drag.at.y === p.at.y))
      void send({ action: 'layout', id: p.id, position: p.at })
  }
  function showActions(d: Device) {
    if (d.id === 'local') inspect(d.id)
    else setMenu(d.id)
  }
  function focusMenuItem(i: number) {
    const buttons = menuEl.current?.querySelectorAll('button')
    if (buttons?.length)
      buttons[(i + buttons.length) % buttons.length].focus({ preventScroll: true })
  }
  function focusDevice() {
    const buttons = board.current?.querySelectorAll<HTMLButtonElement>('[data-screen]')
    const target = Array.from(buttons ?? []).find((el) => el.dataset.screen === menu)
    target?.focus({ preventScroll: true })
  }
  function command(action: string) {
    setMenu(undefined)
    void send({ action }).then((ok) => {
      if (ok) setView(undefined)
    })
  }
  function activate(action: string) {
    if (!menu) return
    focusDevice()
    setMenu(undefined)
    if (action === 'inspect') inspect(menu)
    else void send({ action, id: menu })
  }
  function onKey(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key === 'Escape') {
      if (menu) focusDevice()
      cancel()
      return
    }
    if (menu) {
      const n = Array.from(menuEl.current?.querySelectorAll('button') ?? []).indexOf(
        e.target as HTMLButtonElement,
      )
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        focusMenuItem(n + (e.key === 'ArrowDown' ? 1 : -1))
      }
      return
    }
    if (grip.current) return
    const id = (e.target as HTMLElement).dataset.screen
    const key = e.key.toLowerCase()
    if (e.ctrlKey || e.metaKey) {
      if (key === '+' || key === '=') magnify(view.scale * 1.2)
      else if (key === '-') magnify(view.scale / 1.2)
      else if (key === '0') magnify(1)
      else if (key === 'z' && !e.shiftKey && s.can_undo) command('undoLayout')
      else if ((key === 'y' || (key === 'z' && e.shiftKey)) && s.can_redo) command('redoLayout')
      else return
    } else if (key === 'f') setView(undefined)
    else if (key === 'home') locate()
    else if (id && arrows[e.key]) {
      const at = translated(s.positions[id], vector[arrows[e.key]], e.shiftKey ? 250 : 50)
      if (!devices.some((d) => d.id !== id && overlaps(s.positions[d.id], at)))
        void send({ action: 'nudge', id, position: at })
    } else return
    e.preventDefault()
  }
  function locate() {
    setView({ ...view, ...translated(view, translated(mid, center(s.positions.local), -1)) })
  }
  const settled = drag && proposal?.for === drag ? proposal : undefined
  // While the pointer outruns the local planner, only a plan from this
  // gesture can supply hints. The previous committed route is not a drop target.
  const hint = drag && proposal?.for.id === drag.id ? proposal.lastValid : undefined
  const plan = settled?.plan ?? hint ?? s
  const positions = drag && !settled?.plan ? { ...s.positions, [drag.id]: drag.at } : plan.positions
  const invalid = settled?.plan === null
  const swapping =
    drag &&
    settled?.plan &&
    devices.some((d) => d.id !== drag.id && overlaps(s.positions[d.id], positions[drag.id]))
  const tool = (title: string, run: () => void, icon: React.ReactNode, off = false) => (
    <button type="button" aria-label={title} title={title} disabled={off} onClick={run}>
      {icon}
    </button>
  )
  function menuPoint(d: Device) {
    const box = geo.card(s.positions[d.id], false)
    const x = box.left + box.width / 2 + 10
    const left = x + 216 < area.width ? x : box.left - box.width / 2 - 226
    return {
      left: Math.max(6, Math.min(left, area.width - 222)),
      top: Math.max(6, Math.min(box.top - 85, area.height - 181)),
    }
  }
  let pitch = 20 * view.scale
  while (pitch < 15) pitch *= 2
  while (pitch > 30) pitch /= 2
  return (
    <div
      ref={board}
      className={[
        'board',
        'editable',
        step.x < 226 || step.y < 141 ? 'compact' : '',
        step.x < 124 || step.y < 100 ? 'miniature' : '',
        panning ? 'panning' : '',
        drag ? 'moving-device' : '',
      ].join(' ')}
      style={{
        backgroundPosition: view.x + 'px ' + view.y + 'px',
        backgroundSize: pitch + 'px ' + pitch + 'px',
      }}
      aria-label={t('board_area')}
      tabIndex={0}
      role="group"
      onKeyDown={onKey}
      onPointerDown={begin}
      onPointerMove={onMove}
      onPointerUp={end}
      onPointerCancel={cancel}
      onLostPointerCapture={() => {
        if (grip.current) cancel()
      }}
      onDoubleClick={(e) => {
        if (e.target === e.currentTarget) setView(undefined)
      }}
    >
      <svg className="links" aria-hidden>
        {plan.links.map((link) => {
          if (!positions[link.a] || !positions[link.b]) return null
          const from = geo.endpoint(link, false, positions),
            to = geo.endpoint(link, true, positions)
          const editing = drag && (link.a === drag.id || link.b === drag.id)
          const pending = editing && !settled
          if (editing && (invalid || !hint)) return null
          if (pending) {
            const dir = vector[link.side]
            if ((to.x - from.x) * dir.x + (to.y - from.y) * dir.y <= 0) return null
          }
          const live = active(link.a) && active(link.b)
          const distance = Math.hypot(from.x - to.x, from.y - to.y)
          const spacing = Math.min(0.24, 8 / Math.max(distance, 1))
          const flow = s.focus.mouse === link.a ? -1 : 1
          return (
            <g key={link.a + ':' + link.b}>
              <line
                x1={from.x}
                y1={from.y}
                x2={to.x}
                y2={to.y}
                className={live ? (pending ? 'pending' : editing ? 'proposed' : 'live') : ''}
              />
              {live &&
                !editing &&
                distance > 10 &&
                [-1, 0, 1].map((i) => {
                  const w = 0.5 + i * spacing
                  return (
                    <circle
                      className="signal"
                      key={i}
                      cx={from.x * (1 - w) + to.x * w}
                      cy={from.y * (1 - w) + to.y * w}
                      r={Math.min(i === 0 ? 3.6 : 2.9, distance / 8)}
                      style={{ animationDelay: i * flow * 0.16 - 0.4 + 's' }}
                    />
                  )
                })}
              {editing &&
                !pending &&
                [from, to].map((p, i) => (
                  <circle
                    key={i}
                    cx={p.x}
                    cy={p.y}
                    r="4"
                    fill={live ? 'var(--blue)' : 'var(--muted)'}
                  />
                ))}
            </g>
          )
        })}
      </svg>
      {directions.map((side) => {
        const p = translated(s.positions.local, vector[side], unit),
          pos = center(p)
        const busy = s.links.some(
          (l) =>
            (l.a === 'local' && l.side === side) || (l.b === 'local' && opposite[l.side] === side),
        )
        if (busy || Object.values(s.positions).some((q) => overlaps(p, q))) return null
        if (
          Math.min(pos.x, area.width - pos.x, pos.y, geo.height - pos.y) < 25 ||
          Math.min(step.x, step.y) < 53
        )
          return null
        const name = t('place_device', sideLabel(side))
        return (
          <div
            key={side}
            className={'slot vacant ' + side}
            data-side={side}
            style={{ left: pos.x, top: pos.y }}
          >
            <button className="empty" aria-label={name} title={name} onClick={() => add(side)}>
              <CirclePlus />
            </button>
          </div>
        )
      })}
      {devices.map((d) => {
        const local = d.id === 'local',
          moving = drag?.id === d.id
        const paused = !!s.paused?.includes(d.id)
        const tile = geo.card(positions[d.id], local)
        return (
          <div
            key={d.id}
            className={
              'slot filled ' +
              (local ? 'home' : d.side) +
              (moving ? ' dragging' : '') +
              (paused ? ' suspended' : '')
            }
            style={tile}
          >
            <button
              data-screen={d.id}
              className={
                'screen ' +
                (local ? 'local' : 'peer') +
                (moving ? ' moving' : '') +
                (moving && invalid ? ' invalid' : '') +
                (!local && !d.online ? ' offline' : '')
              }
              title={
                local
                  ? t('local_settings')
                  : d.name + ' · ' + d.w + ' × ' + d.h + '\n' + t('canvas_keys')
              }
              aria-haspopup={local ? undefined : 'menu'}
              aria-expanded={local ? undefined : d.id === menu}
              onContextMenu={(e) => {
                e.preventDefault()
                if (!grip.current) showActions(d)
              }}
              onClick={(e) => {
                if (!e.detail || !blockClick.current) showActions(d)
                blockClick.current = false
              }}
            >
              <Display d={d} s={s} />
            </button>
            {paused && tile.width >= 72 && tile.height >= 50 && (
              <button
                className="resume-device"
                aria-label={t('resume_input')}
                title={t('restore_tip')}
                onClick={() => send({ action: 'resumeInput', id: d.id })}
              >
                <Play />
                {tile.width > 136 && t('resume_short')}
              </button>
            )}
          </div>
        )
      })}
      {(invalid || swapping) && (
        <span className={'drop-notice' + (invalid ? ' invalid' : '')} role="status">
          {invalid ? t('canvas_invalid') : t('canvas_exchange')}
        </span>
      )}
      <div className="canvas-tools">
        {tool(t('canvas_out'), () => magnify(view.scale / 1.2), <Minus />, view.scale <= geo.min)}
        {tool(t('canvas_actual'), () => magnify(1), Math.round(view.scale * 100) + '%')}
        {tool(t('canvas_in'), () => magnify(view.scale * 1.2), <Plus />, view.scale >= 2.5)}
        {tool(t('canvas_fit'), () => setView(undefined), <Scan />)}
        {tool(t('canvas_recenter'), locate, <LocateFixed />)}
        {(s.can_undo || s.can_redo) && (
          <>
            {tool(t('canvas_undo'), () => command('undoLayout'), <Undo2 />, !s.can_undo)}
            {tool(t('canvas_redo'), () => command('redoLayout'), <Redo2 />, !s.can_redo)}
          </>
        )}
      </div>
      {s.custom_layout && (
        <button
          className="reset-layout icon"
          title={t('reset_layout')}
          aria-label={t('reset_layout')}
          onClick={() => command('resetLayout')}
        >
          <Grid2x2 />
        </button>
      )}
      {selected && (
        <div
          ref={menuEl}
          role="menu"
          className="canvas-menu"
          aria-label={t('canvas_menu', selected.name)}
          style={menuPoint(selected)}
          onBlur={(e) => {
            if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) setMenu(undefined)
          }}
        >
          <strong dir="auto">{selected.name}</strong>
          <button
            role="menuitem"
            title={disabled ? t('restore_tip') : t('pause_tip')}
            onClick={() => activate(disabled ? 'resumeInput' : 'pauseInput')}
          >
            {disabled ? <Play /> : <Pause />}
            {disabled ? t('resume_input') : t('pause_input')}
          </button>
          <button role="menuitem" onClick={() => activate('inspect')}>
            <Move />
            {t('position_details')}
          </button>
          {selected.online && (
            <button
              role="menuitem"
              className="leave-device"
              title={t('disconnect_tip')}
              onClick={() => activate('disconnect')}
            >
              <Unlink />
              {t('device_disconnect')}
            </button>
          )}
        </div>
      )}
    </div>
  )
}
