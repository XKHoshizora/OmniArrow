import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Check,
  Copy,
  RefreshCw,
  ChevronDown,
  ShieldCheck,
  X,
} from 'lucide-react'
import { directions, sides, type Props, type Side, type Device } from './api'

type Closeable = Props & { close: () => void }

export function Modal({
  children,
  close,
  error,
}: {
  children: ReactNode
  close: () => void
  error: string
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const d = dialog.current!
    d.showModal()
    return () => d.close()
  }, [])
  return (
    <dialog
      ref={dialog}
      aria-labelledby="dialog-title"
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
    >
      <button className="icon close" aria-label="关闭" onClick={close}>
        <X />
      </button>
      {children}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </dialog>
  )
}

function Direction({
  current,
  disabled = [],
  pick,
}: {
  current?: Side
  disabled?: Side[]
  pick: (side: Side) => void
}) {
  const arrows = { left: ArrowLeft, right: ArrowRight, up: ArrowUp, down: ArrowDown }
  return (
    <div className="directions">
      {directions.map((side) => {
        const Icon = arrows[side]
        return (
          <button
            key={side}
            aria-pressed={side === current}
            disabled={disabled.includes(side)}
            onClick={() => pick(side)}
          >
            <Icon />
            {sides[side]}
          </button>
        )
      })}
    </div>
  )
}

export function Connect({
  s,
  send,
  close,
  side: initial,
  hostOnly,
}: Closeable & { side?: Side; hostOnly: boolean }) {
  const [join, setJoin] = useState(false)
  const [net, setNet] = useState(false)
  const used = s.devices.map((d) => d.side)
  const [side, setSide] = useState(initial ?? directions.find((p) => !used.includes(p)))
  const [chosenIP, setIP] = useState('')
  const ip = s.address || (s.addresses.includes(chosenIP) ? chosenIP : s.addresses[0]) || ''
  const [addr, setAddr] = useState('')
  const existing = s.role === 'host'
  async function start() {
    if (
      await send({
        action: join ? 'join' : hostOnly ? 'host' : 'invite',
        addr: join ? addr.trim() : ip,
        side,
      })
    )
      close()
  }
  return (
    <>
      <h2 id="dialog-title">{hostOnly ? '启动共享' : '添加设备'}</h2>
      {!hostOnly && !existing && (
        <div className="segmented">
          <button aria-pressed={!join} onClick={() => setJoin(false)}>
            本机作为主机
          </button>
          <button aria-pressed={join} onClick={() => setJoin(true)}>
            连接主机
          </button>
        </div>
      )}
      {join ? (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            start()
          }}
        >
          <p>在键鼠所在的电脑上创建邀请，输入六位连接码。</p>
          <label>
            连接码或主机地址
            <input
              placeholder="输入六位连接码，也可粘贴地址"
              value={addr}
              autoComplete="off"
              onChange={(e) => setAddr(e.target.value)}
            />
          </label>
          {s.hosts.map((a) => (
            <button type="button" className="net-row" key={a} onClick={() => setAddr(a)}>
              {a} · 已信任
            </button>
          ))}
          <button className="primary wide" disabled={!addr.trim()}>
            连接主机
          </button>
        </form>
      ) : (
        <>
          <p>
            {hostOnly
              ? '使用本机的键盘和鼠标。已配对的设备可主动连接，新设备需要先创建邀请。'
              : '键鼠连接在这台电脑上。请选择另一台设备的屏幕位置，再到那台电脑上连接本机。'}
          </p>
          {!existing && (
            <>
              <button
                type="button"
                className="net-row"
                aria-expanded={net}
                onClick={() => setNet(!net)}
              >
                网络选项 · {ip === s.addresses[0] ? '自动选择' : ip || '未连接'}
                <ChevronDown />
              </button>
              {(net || !ip) && (
                <div className="net-list">
                  {s.addresses.map((a) => (
                    <button
                      key={a}
                      className="net-row"
                      aria-pressed={ip === a}
                      onClick={() => {
                        setIP(a)
                        setNet(false)
                      }}
                    >
                      {a}
                      {ip === a && <Check />}
                    </button>
                  ))}
                  <button className="net-row" onClick={() => send({ action: 'refresh' })}>
                    刷新网络地址
                    <RefreshCw />
                  </button>
                </div>
              )}
            </>
          )}
          {!hostOnly && (
            <>
              <h3>放置位置</h3>
              <Direction current={side} disabled={used} pick={setSide} />
              {!side && <p>四个方向均已占用。点击屏幕可移除已配对的设备。</p>}
            </>
          )}
          <button className="primary wide" disabled={!ip || (!hostOnly && !side)} onClick={start}>
            {hostOnly ? '启动共享' : '创建邀请'}
          </button>
        </>
      )}
    </>
  )
}

export function Invitation({ s, close }: Closeable) {
  const [copied, setCopied] = useState(false)
  const code = s.locator?.replace(/^(.{3})(.{3})$/, '$1 $2') || s.address
  return (
    <>
      <h2 id="dialog-title">等待设备连接</h2>
      <p>在另一台电脑上打开 Omni Arrow 0.5.0 或更高版本，点「连接主机」，输入下方连接码或地址。</p>
      <button
        className="code"
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(code)
            setCopied(true)
          } catch {
            setCopied(false)
          }
        }}
        title="复制连接码或地址"
      >
        {code}
        {copied ? <Check /> : <Copy />}
      </button>
      <p>
        {s.locator && (
          <>
            主机地址 {s.address}。首次连接请在两台电脑上核对配对码。
            <br />
          </>
        )}
        屏幕将放在本机{s.invite && sides[s.invite]}。邀请还剩 {s.remaining} 秒。
      </p>
      <button className="wide" onClick={close}>
        取消邀请
      </button>
    </>
  )
}

export function Pair({ s, send, close }: Closeable) {
  const p = s.pair!
  return (
    <>
      <h2 id="dialog-title">核对配对码</h2>
      <p>
        <b dir="auto">{p.peer.name}</b> · {p.peer.os}
      </p>
      <p>
        {s.role === 'receiver' ? '此设备将能控制本机的鼠标和键盘。' : '你的键鼠将能控制这台设备。'}
        仅当两台电脑显示的配对码完全一致时，才确认连接。
      </p>
      <div className="code" dir="ltr">
        {p.code}
      </div>
      <div className="dialog-actions">
        <button onClick={close}>取消</button>
        <button
          className="primary"
          disabled={p.approved}
          onClick={() => send({ action: 'approve', code: p.code })}
        >
          <ShieldCheck />
          {p.approved ? '等待对方确认' : '配对码一致，确认'}
        </button>
      </div>
    </>
  )
}

export function DeviceInfo({ d, send, close }: Closeable & { d: Device }) {
  const [confirm, setConfirm] = useState(false)
  return (
    <>
      <h2 id="dialog-title" dir="auto">
        {d.name}
      </h2>
      <p>
        {d.os} · {d.w} × {d.h} · {d.online ? '在线' : '离线'}
      </p>
      <h3>放置位置</h3>
      <Direction
        current={d.side}
        pick={async (side) => {
          if (await send({ action: 'layout', side, id: d.id })) close()
        }}
      />
      <p>选择已占用的位置会交换两台设备。调整后键鼠返回本机。</p>
      <h3>设备公钥指纹 · SHA-256</h3>
      <code>{d.id}</code>
      <button
        className="danger wide"
        onClick={async () => {
          if (!confirm) {
            setConfirm(true)
            return
          }
          if (await send({ action: 'forget', id: d.id })) close()
        }}
      >
        {confirm ? '确认断开并撤销信任' : '移除设备'}
      </button>
    </>
  )
}

function CopyAddress({ addr }: { addr: string }) {
  const [copied, set] = useState(false)
  return (
    <button
      className="net-row"
      title="复制地址"
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(addr)
          set(true)
          window.setTimeout(() => set(false), 1600)
        } catch {
          set(false)
        }
      }}
    >
      {addr}
      {copied ? <Check /> : <Copy />}
    </button>
  )
}
export function Settings({ s, send, close }: Closeable) {
  const [name, setName] = useState(s.local.name)
  const idle = s.role === 'idle'
  return (
    <>
      <h2 id="dialog-title">本机设置</h2>
      <label>
        设备名称
        <input
          value={name}
          disabled={!idle}
          maxLength={32}
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      {!idle && <p>当前地址为 {s.address}，暂停共享后可修改设置。</p>}
      {idle && name !== s.local.name && (
        <button
          className="primary wide"
          onClick={async () => {
            if (await send({ action: 'rename', name })) close()
          }}
        >
          保存名称
        </button>
      )}
      <h3>本机局域网地址</h3>
      {s.addresses.map((a) => (
        <CopyAddress key={a} addr={a} />
      ))}
      {s.hosts.length > 0 && (
        <>
          <h3>已信任的主机</h3>
          {s.hosts.map((addr) => (
            <div key={addr} className="host-row">
              {addr}
              <button disabled={!idle} onClick={() => send({ action: 'forgetHost', addr })}>
                移除信任
              </button>
            </div>
          ))}
        </>
      )}
      <h3>键盘跟随方式</h3>
      <p>
        智能跟随默认与鼠标一起跨屏。若前 0.9
        秒内输入过文字，键盘会留在原处，直到你松开按键并单击另一块屏幕。点击跟随只认左键单击，始终同步则在跨屏时切换。
      </p>
      <h3>主机快捷键</h3>
      <p>
        <kbd>F11</kbd> 固定键盘或恢复跟随。直接从键盘下拉框选择设备也会固定键盘。
        <br />
        <kbd>F12</kbd> 立即将鼠标与键盘收回本机。
      </p>
      <p>
        关闭浏览器不会停止共享。
        {s.local.os === 'Windows'
          ? '点击任务栏通知区域的蓝色箭头可重新打开控制台、停止共享或退出。'
          : s.local.os === 'macOS'
            ? '点击屏幕顶部菜单栏的箭头可重新打开控制台、停止共享或退出。'
            : '再次打开 Omni Arrow 可返回控制台。'}
        退出程序会断开所有设备。
      </p>
      <button className="wide" onClick={() => send({ action: 'quit' })}>
        退出 Omni Arrow
      </button>
    </>
  )
}
