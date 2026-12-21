import { useLayoutEffect, useRef, useState } from 'react'
import {
  ChevronDown,
  ChevronUp,
  ChevronsDown,
  ChevronsUp,
  Keyboard,
  Laptop,
  Monitor,
  Mouse,
  Pin,
  PinOff,
} from 'lucide-react'
import { t } from './i18n'
import { type Device, type Props, type Side, type Status } from './api'
import { unit, vector } from './viewport'
import { Wire, directions } from './Wire'

export function ReceiverBoard({ s }: { s: Status }) {
  const offset = s.receiver_offset
  const board = useRef<HTMLDivElement>(null)
  const tile = useRef<HTMLDivElement>(null)
  const [size, measure] = useState({ w: 0, h: 0, tileW: 0, tileH: 0 })
  const visible = !!s.controller && !!offset
  useLayoutEffect(() => {
    if (!visible) return
    const area = board.current!
    const screen = tile.current!
    const observer = new ResizeObserver(() => {
      measure({
        w: area.clientWidth,
        h: area.clientHeight,
        tileW: screen.offsetWidth,
        tileH: screen.offsetHeight,
      })
    })
    observer.observe(area)
    observer.observe(screen)
    return () => observer.disconnect()
  }, [visible])
  if (!s.controller || !offset) return null
  const span = Math.max(unit, Math.abs(offset.x), Math.abs(offset.y))
  const dx = (25 * offset.x) / span
  const dy = (25 * offset.y) / span
  const side: Side =
    Math.abs(dx) >= Math.abs(dy) ? (dx > 0 ? 'right' : 'left') : dy > 0 ? 'down' : 'up'
  const edge = vector[side]
  // Receiver cards mirror the host's axes without editing its routing plan.
  const endpoint = (sign: number) => {
    const center = {
      x: (size.w * (50 + sign * dx)) / 100 - (sign * edge.x * size.tileW) / 2,
      y: (size.h * (50 + sign * dy)) / 100 - (sign * edge.y * size.tileH) / 2,
    }
    return { ...center, start: center, end: center }
  }
  return (
    <div ref={board} className="board receiver-board" aria-label={t('board_area')}>
      <svg className="links" aria-hidden>
        {size.w > 0 && (
          <Wire
            link={{ a: s.controller.id, b: s.local.id, side }}
            from={endpoint(-1)}
            to={endpoint(1)}
            status={s}
            live={s.ready && !s.receiver_paused}
          />
        )}
      </svg>
      {[s.controller, s.local].map((d, index) => {
        const sign = index ? 1 : -1
        return (
          <div
            key={d.id}
            ref={index ? tile : undefined}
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

export function Display({ d, s }: { d: Device; s: Status }) {
  const local = d.id === 'local'
  const Icon = d.os === 'macOS' ? Laptop : Monitor
  const transfer = s.traffic?.[d.id]
  const direct =
    transfer &&
    (s.role === 'receiver'
      ? s.receiver_offset && !s.receiver_paused
      : !s.paused?.includes(d.id) &&
        s.links.some(({ a, b }) => (a === 'local' && b === d.id) || (b === 'local' && a === d.id)))
  return (
    <>
      <span className="tile-head">
        <Icon className="display-icon" aria-hidden />
        {transfer && !direct && (
          <span className="transfer-port" aria-hidden>
            {directions(transfer, s.role === 'host', true).map(({ key, forward }) => {
              const Arrow =
                key === 'input'
                  ? forward
                    ? ChevronDown
                    : ChevronUp
                  : forward
                    ? ChevronsDown
                    : ChevronsUp
              return <Arrow key={key} className={key === 'input' ? 'input' : 'pictures'} />
            })}
          </span>
        )}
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
                devices={[s.local, ...s.devices.filter((d) => !s.paused?.includes(d.id))]}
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
