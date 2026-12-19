import { type PointerEvent, useRef, useState } from 'react'
import {
  ChevronDown,
  CirclePlus,
  Keyboard,
  Laptop,
  Monitor,
  Mouse,
  Pin,
  PinOff,
} from 'lucide-react'
import { t } from './i18n'
import { directions, sideLabel, type Device, type Props, type Side, type Status } from './api'

type BoardProps = Props & { add: (side: Side) => void; inspect: (id: string) => void }
type Drag = { d: Device; x: number; y: number; over?: Side }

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
  const start = useRef<{ x: number; y: number; dragged: boolean } | null>(null)
  const [drag, setDrag] = useState<Drag>()
  function begin(e: PointerEvent<HTMLButtonElement>) {
    if (e.button !== 0 || !e.isPrimary) return
    e.currentTarget.setPointerCapture(e.pointerId)
    start.current = { x: e.clientX, y: e.clientY, dragged: false }
  }
  function destination(e: PointerEvent<HTMLButtonElement>) {
    return document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-side]')
      ?.dataset.side as Side | undefined
  }
  function move(e: PointerEvent<HTMLButtonElement>, d: Device) {
    const a = start.current
    if (!a || !e.currentTarget.hasPointerCapture(e.pointerId)) return
    const x = e.clientX - a.x,
      y = e.clientY - a.y
    if (!a.dragged && Math.hypot(x, y) < 5) return
    a.dragged = true
    setDrag({ d, x, y, over: destination(e) })
  }
  function drop(e: PointerEvent<HTMLButtonElement>, d: Device) {
    if (!e.isPrimary || !e.currentTarget.hasPointerCapture(e.pointerId)) return
    // Pointer-up can precede the render of the last pointer-move.
    const over = destination(e)
    if (start.current?.dragged && over && over !== d.side) {
      send({ action: 'layout', id: d.id, side: over })
    }
    setDrag(undefined)
  }
  const tall = s.devices.some((d) => d.side === 'up' || d.side === 'down')
  return (
    <div className={'board' + (tall ? ' tall' : '')} aria-label={t('board_area')}>
      <button className="screen local" onClick={() => inspect('local')} title={t('local_settings')}>
        <Display d={s.local} s={s} />
      </button>
      {directions.map((side) => {
        const d = s.devices.find((item) => item.side === side)
        const active = drag && d && drag.d.id === d.id
        return (
          <div
            key={side}
            className={'slot ' + side + (drag?.over === side ? ' over' : '') + (d ? ' filled' : '')}
            data-side={side}
          >
            {d ? (
              <button
                className={'screen peer' + (active ? ' moving' : '') + (d.online ? '' : ' offline')}
                title={
                  d.name + ' · ' + sideLabel(side) + ' · ' + (d.online ? t('online') : t('offline'))
                }
                onPointerDown={begin}
                onPointerMove={(e) => move(e, d)}
                onPointerUp={(e) => drop(e, d)}
                onPointerCancel={() => {
                  start.current = null
                  setDrag(undefined)
                }}
                onClick={(e) => {
                  if (!e.detail || !start.current?.dragged) inspect(d.id)
                  start.current = null
                }}
                style={
                  active ? { transform: 'translate(' + drag.x + 'px,' + drag.y + 'px)' } : undefined
                }
              >
                <Display d={d} s={s} />
              </button>
            ) : (
              <button
                className="empty"
                aria-label={t('place_device', sideLabel(side))}
                title={t('place_device', sideLabel(side))}
                onClick={() => add(side)}
              >
                <CirclePlus />
              </button>
            )}
          </div>
        )
      })}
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
