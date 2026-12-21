import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import {
  CircleHelp,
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
import { Inputs, ReceiverBoard } from './Board'
import { Board } from './Canvas'
import { t } from './i18n'
import { Connect, DeviceInfo, Settings, Modal, Pair, Invitation, Guide } from './Dialogs'
import './style.css'

type Panel =
  | { type: 'connect' | 'start'; side?: Side; join?: boolean }
  | { type: 'guide' }
  | { type: 'settings' }
  | { type: 'device'; id: string }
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
      {s.receiver_offset ? <ReceiverBoard s={s} /> : <Monitor />}
      <h1>
        {s.host_paused
          ? t('wait_resume')
          : s.reconnecting
            ? t('reconnecting')
            : s.controller
              ? t('receiving_input')
              : t('connect_host')}
      </h1>
      <p>
        {s.controller ? s.controller.name + ' · ' : ''}
        {s.address}
      </p>
      {s.ready && !s.receiver_offset && <p>{t('layout_unavailable')}</p>}
      {s.receiver_paused && <p role="status">{t('controls_paused')}</p>}
      {s.receiver_offset && (
        <p>
          {t('follow')} · {s.focus.split ? t('keyboard_pinned') : t(s.mode)}
        </p>
      )}
      <p>{t(s.reconnecting ? 'wait_resume_help' : 'receiver_info')}</p>
      <button onClick={() => send({ action: 'stop' })}>
        {s.reconnecting ? t('cancel_retry') : s.ready ? t('disconnect') : t('stop_connect')}
      </button>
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
        <p>{offline || t('connecting_local')}</p>
      </main>
    )
  const receiving = s.role === 'receiver'
  const idle = s.role === 'idle'
  const encrypted = s.ready && (!!s.controller || s.devices.some((d) => d.online))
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
    <Settings {...props} guide={() => open({ type: 'guide' })} />
  ) : panel?.type === 'guide' && idle ? (
    <Guide
      {...props}
      choose={(join) => open({ type: !join && s.devices.length ? 'start' : 'connect', join })}
    />
  ) : panel && panel.type !== 'device' && panel.type !== 'guide' ? (
    <Connect
      {...props}
      startJoining={panel.join}
      side={panel.side}
      hostOnly={panel.type === 'start'}
    />
  ) : null
  const issue = (!dialog && error) || s.problem
  const waiting = s.host_paused ? t('host_paused') : t('reconnecting')
  function toggleSharing() {
    if (!idle) return send({ action: 'stop' })
    if (s?.recent_host) return send({ action: 'host', addr: s.recent_host })
    open({ type: 'start' })
  }
  return (
    <>
      <header>
        <div className="bar">
          <Brand />
          <div className="actions">
            <span className="status" role="status">
              <i className={'dot ' + (s.ready ? 'on' : '')} />
              {idle
                ? t('idle')
                : !s.ready
                  ? s.reconnecting
                    ? waiting
                    : t('connecting')
                  : receiving
                    ? t('linked')
                    : t('sharing')}
            </span>
            <button className="power" onClick={toggleSharing}>
              {idle ? <Play /> : <Pause />}
              {idle
                ? t('start')
                : s.reconnecting
                  ? t('cancel_retry')
                  : receiving
                    ? t('disconnect')
                    : t('pause_share')}
            </button>
            <span className="separator" />
            <button
              className="icon"
              aria-label={t('settings')}
              onClick={() => open({ type: 'settings' })}
            >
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
              aria-label={t('dismiss_alert')}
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
                <h1>{t('layout')}</h1>
                {idle && !s.devices.length ? (
                  <button className="guide-link" onClick={() => open({ type: 'guide' })}>
                    <CircleHelp />
                    {t('toolbar_guide')}
                  </button>
                ) : (
                  <p title={t('canvas_keys')}>{t('canvas_hint')}</p>
                )}
              </div>
              <button className="primary" onClick={() => open({ type: 'connect' })}>
                <Plus />
                {t('add')}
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
              title={t('return_home')}
              disabled={idle}
              onClick={() => send({ action: 'home' })}
            >
              <kbd>F12</kbd>
              {t('web_return')}
            </button>
          )}
          <span title={encrypted ? t('security_tip') : undefined}>
            {encrypted ? (
              <>
                <ShieldCheck className="green" />
                {t('hybrid')}
              </>
            ) : (
              <>
                <LockKeyhole />
                {t('lan_only')}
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
