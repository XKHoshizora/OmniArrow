import { useRef, useState } from 'react'
import { ChevronDown, Keyboard, Laptop, Monitor, Mouse, Pin, PinOff } from 'lucide-react'
import { t } from './i18n'
import { type Device, type Props, type Status } from './api'
const unit = 1000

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
          className={s.ready && !s.receiver_paused ? 'live' : ''}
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

export function Display({ d, s }: { d: Device; s: Status }) {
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
