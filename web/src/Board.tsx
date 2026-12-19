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
import { directions, sides, type Device, type Props, type Side, type Status } from './api'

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
          <span className="self">本机</span>
        ) : (
          <span
            className={'dot ' + (d.online ? 'on' : '')}
            aria-label={d.online ? '在线' : '离线'}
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
          {s.focus.mouse === d.id && <Mouse aria-label="鼠标" />}
          {s.focus.keyboard === d.id && <Keyboard aria-label="键盘" />}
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
  function move(e: PointerEvent<HTMLButtonElement>, d: Device) {
    const a = start.current
    if (!a || !e.currentTarget.hasPointerCapture(e.pointerId)) return
    const x = e.clientX - a.x,
      y = e.clientY - a.y
    if (!a.dragged && Math.hypot(x, y) < 5) return
    a.dragged = true
    const over = document
      .elementFromPoint(e.clientX, e.clientY)
      ?.closest<HTMLElement>('[data-side]')?.dataset.side as Side | undefined
    setDrag({ d, x, y, over })
  }
  function drop() {
    if (drag && drag.over && drag.over !== drag.d.side)
      send({ action: 'layout', id: drag.d.id, side: drag.over })
    setDrag(undefined)
  }
  const tall = s.devices.some((d) => d.side === 'up' || d.side === 'down')
  return (
    <div className={'board' + (tall ? ' tall' : '')} aria-label="屏幕布局画布">
      <button className="screen local" onClick={() => inspect('local')} title="本机设置">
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
                title={d.name + ' · ' + sides[side] + (d.online ? ' · 在线' : ' · 离线')}
                onPointerDown={begin}
                onPointerMove={(e) => move(e, d)}
                onPointerUp={drop}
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
                aria-label={'在' + sides[side] + '添加设备'}
                title={'在' + sides[side] + '添加设备'}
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
    ['smart', '智能跟随', '平时跨屏即跟随，刚输入过文字时等左键单击再跟随。'],
    ['click', '点击跟随', '移动与滚动只切换鼠标，左键单击后键盘跟随。'],
    ['always', '始终同步', '鼠标跨屏时，键盘同步切换。'],
  ] as const
  const keyboard = [s.local, ...s.devices].find((d) => d.id === s.focus.keyboard)?.name
  return (
    <section className="controls">
      <div className="section-row">
        <h2>输入控制</h2>
        <div className="segmented modes" role="group" aria-label="键盘跟随方式">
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
            title="F11 · 固定或解除固定，跟随方式会保留"
            onClick={() => send({ action: 'split', split: !pinned })}
          >
            {pinned ? <PinOff /> : <Pin />}
            {pinned ? '解除固定' : '固定键盘'}
            <kbd>F11</kbd>
          </button>
        )}
      </div>
      {(pinned || s.focus.keyboard !== s.focus.mouse) && (
        <p className="focus-note" role="status">
          {pinned ? (
            <>
              键盘已固定在 <b dir="auto">{keyboard}</b>，鼠标可自由跨屏。
            </>
          ) : (
            <>
              键盘仍在 <b dir="auto">{keyboard}</b>，松开按键后单击目标屏幕即可切换。
            </>
          )}
        </p>
      )}
      <div className="targets">
        {(['mouse', 'keyboard'] as const).map((which) => {
          const name = which === 'mouse' ? '鼠标' : '键盘'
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
        title={name === '键盘' ? '选择设备会固定键盘，按 F11 恢复跟随' : '选择鼠标控制的设备'}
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
              {d.online ? '' : '（离线）'}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}
