import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import {
  LockKeyhole,
  Monitor,
  Pause,
  Play,
  Plus,
  Settings as Gear,
  ShieldCheck,
  X,
} from 'lucide-react'
import { useConsole, type Props, type Side } from './api'
import { Board, Inputs } from './Board'
import { Connect, DeviceInfo, Settings, Modal, Pair, Invitation } from './Dialogs'
import './style.css'

type Panel =
  { type: 'connect' | 'start'; side?: Side } | { type: 'settings' } | { type: 'device'; id: string }
function Brand() {
  return (
    <div className="brand">
      <img src="/cursor.svg" alt="" />
      Omni Arrow
    </div>
  )
}

function Receiving({ s, send }: Props) {
  return (
    <div className="receiving">
      <Monitor />
      <h1>{s.controller ? '正在接收键鼠输入' : '正在连接主机…'}</h1>
      <p>
        {s.controller?.name} · {s.address}
      </p>
      <p>主机连接期间可以操作这台电脑。断开后需从本机重新连接。</p>
      <button onClick={() => send({ action: 'stop' })}>{s.ready ? '断开连接' : '取消连接'}</button>
    </div>
  )
}

function App() {
  const { s, send, error, offline, clear } = useConsole()
  const [panel, setPanel] = useState<Panel>()
  if (!s || offline)
    return (
      <main className="standby">
        <Brand />
        <p>{offline || '正在连接本机…'}</p>
      </main>
    )
  const receiving = s.role === 'receiver'
  const idle = s.role === 'idle'
  const encrypted = !!s.controller || s.devices.some((d) => d.online)
  const device = panel?.type === 'device' ? s.devices.find((d) => d.id === panel.id) : undefined
  function open(p: Panel) {
    clear()
    if (s?.role === 'idle' && (p.type === 'start' || p.type === 'connect'))
      send({ action: 'refresh' })
    setPanel(p)
  }
  function close() {
    clear()
    if (s?.pair) send({ action: s.pair.approved ? 'cancelInvite' : 'reject', code: s.pair.code })
    else if (s?.invite) send({ action: 'cancelInvite' })
    setPanel(undefined)
  }
  const props = { s, send, close }
  const dialog = s.pair ? (
    <Pair {...props} />
  ) : s.invite ? (
    <Invitation {...props} />
  ) : device ? (
    <DeviceInfo {...props} d={device} />
  ) : panel?.type === 'settings' ? (
    <Settings {...props} />
  ) : panel && panel.type !== 'device' ? (
    <Connect {...props} side={panel.side} hostOnly={panel.type === 'start'} />
  ) : null
  const issue = (!dialog && error) || s.problem
  return (
    <>
      <header>
        <div className="bar">
          <Brand />
          <div className="actions">
            <span className="status" role="status">
              <i className={'dot ' + (s.ready ? 'on' : '')} />
              {idle ? '未共享' : !s.ready ? '连接中' : receiving ? '已连接' : '共享中'}
            </span>
            <button
              className="power"
              onClick={() => (idle ? open({ type: 'start' }) : send({ action: 'stop' }))}
            >
              {idle ? <Play /> : <Pause />}
              {idle ? '启动共享' : receiving ? '断开连接' : '暂停共享'}
            </button>
            <span className="separator" />
            <button className="icon" aria-label="设置" onClick={() => open({ type: 'settings' })}>
              <Gear />
            </button>
          </div>
        </div>
      </header>
      <main>
        {issue && (
          <div className="notice" role="alert">
            {issue}
            <button
              aria-label="关闭提示"
              className="icon"
              onClick={() => {
                clear()
                send({ action: 'clear' })
              }}
            >
              <X />
            </button>
          </div>
        )}
        {receiving ? (
          <Receiving s={s} send={send} />
        ) : (
          <>
            <div className="title-row">
              <div className="intro">
                <h1>屏幕布局</h1>
                <p>拖动设备，按照桌面上的实际位置排列。</p>
              </div>
              <button className="primary" onClick={() => open({ type: 'connect' })}>
                <Plus />
                添加设备
              </button>
            </div>
            <Board
              s={s}
              send={send}
              add={(side) => open({ type: 'connect', side })}
              inspect={(id) => open(id === 'local' ? { type: 'settings' } : { type: 'device', id })}
            />
            <Inputs s={s} send={send} />
          </>
        )}
        <footer>
          {!receiving && (
            <button
              className="return"
              title="收回键鼠"
              disabled={idle}
              onClick={() => send({ action: 'home' })}
            >
              <kbd>F12</kbd>立即返回本机
            </button>
          )}
          <span title={encrypted ? 'TLS 1.3 · 混合后量子密钥协商 · X25519MLKEM768' : undefined}>
            {encrypted ? (
              <>
                <ShieldCheck className="green" />
                混合加密
              </>
            ) : (
              <>
                <LockKeyhole />
                仅限局域网
              </>
            )}
          </span>
        </footer>
      </main>
      {dialog && (
        <Modal close={close} error={error}>
          {dialog}
        </Modal>
      )}
    </>
  )
}

createRoot(document.getElementById('root')!).render(<App />)
