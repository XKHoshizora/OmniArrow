import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Check,
  Copy,
  CircleHelp,
  Monitor,
  Keyboard,
  ChevronRight,
  RefreshCw,
  ChevronDown,
  ShieldCheck,
  X,
} from 'lucide-react'
import { t, type Language } from './i18n'
import { directions, sideLabel, type Props, type Side, type Device } from './api'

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
      <button className="icon close" aria-label={t('web_modal_close')} onClick={close}>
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

function Direction({ current, pick }: { current?: Side; pick: (side: Side) => void }) {
  const arrows = { left: ArrowLeft, right: ArrowRight, up: ArrowUp, down: ArrowDown }
  return (
    <div className="directions" role="group" aria-label={t('position')}>
      <span>
        <Monitor />
        {t('local')}
      </span>
      {directions.map((side) => {
        const Icon = arrows[side]
        return (
          <button
            key={side}
            aria-pressed={side === current}
            style={{ gridArea: side }}
            onClick={() => pick(side)}
          >
            <Icon />
            {sideLabel(side)}
          </button>
        )
      })}
    </div>
  )
}

function LanguagePicker({ s, send }: Props) {
  const options: [Language, string][] = [
    ['system', t('system')],
    ['zh', '简体中文'],
    ['en', 'English'],
    ['ja', '日本語'],
  ]
  return (
    <div className="segmented languages" role="group" aria-label={t('language')}>
      {options.map(([value, label]) => (
        <button
          key={value}
          lang={value === 'system' ? undefined : value}
          aria-pressed={s.language === value}
          onClick={() => send({ action: 'language', language: value })}
        >
          {label}
        </button>
      ))}
    </div>
  )
}

export function Guide({ s, send, close, choose }: Closeable & { choose: (join: boolean) => void }) {
  return (
    <>
      <h2 id="dialog-title">{t('guide')}</h2>
      <LanguagePicker s={s} send={send} />
      <h3>{t('choose_role')}</h3>
      <p>{t('same_lan')}</p>
      <button className="role-option" onClick={() => choose(false)}>
        <Keyboard />
        <span>
          <b>{t('use_here')}</b>
          <small>{t(s.devices.length ? 'paired_here' : 'use_here_tip')}</small>
        </span>
        <ChevronRight />
      </button>
      <button className="role-option" onClick={() => choose(true)}>
        <Monitor />
        <span>
          <b>{t('use_there')}</b>
          <small>{t('use_there_tip')}</small>
        </span>
        <ChevronRight />
      </button>
      <p>{t('web_tip')}</p>
      <button className="wide" onClick={close}>
        {t('skip')}
      </button>
    </>
  )
}

export function Connect({
  s,
  send,
  close,
  side: initial,
  hostOnly,
  startJoining = false,
}: Closeable & { side?: Side; hostOnly: boolean; startJoining?: boolean }) {
  const [join, setJoin] = useState(startJoining)
  const [net, setNet] = useState(false)
  const used = s.devices.map((d) => d.side)
  const [side, setSide] = useState<Side>(
    initial ?? directions.find((p) => !used.includes(p)) ?? 'right',
  )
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
      <h2 id="dialog-title">{hostOnly ? t('start') : t('add')}</h2>
      {!hostOnly && !existing && (
        <div className="segmented">
          <button aria-pressed={!join} onClick={() => setJoin(false)}>
            {t('local_host')}
          </button>
          <button aria-pressed={join} onClick={() => setJoin(true)}>
            {t('join')}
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
          <p>{t('join_help')}</p>
          <label>
            {t('code_or_address')}
            <input
              placeholder={t('code_hint')}
              value={addr}
              autoComplete="off"
              onChange={(e) => setAddr(e.target.value)}
            />
          </label>
          {s.hosts.map((a) => (
            <button type="button" className="net-row" key={a} onClick={() => setAddr(a)}>
              {a} · {t('trusted')}
            </button>
          ))}
          <button className="primary wide" disabled={!addr.trim()}>
            {t('join')}
          </button>
        </form>
      ) : (
        <>
          <p>{t(hostOnly ? 'paired_hint' : 'place_hint')}</p>
          {!existing && (
            <>
              <button
                type="button"
                className="net-row"
                aria-expanded={net}
                onClick={() => setNet(!net)}
              >
                {ip && ip === s.addresses[0]
                  ? t('auto_network')
                  : t('network_selected', ip || t('not_connected'))}
                <ChevronDown />
              </button>
              {(net || !ip) && (
                <>
                  <button className="net-row" onClick={() => send({ action: 'refresh' })}>
                    {t('refresh')}
                    <RefreshCw />
                  </button>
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
                  </div>
                </>
              )}
            </>
          )}
          {!hostOnly && (
            <>
              <h3>{t('position')}</h3>
              <Direction current={side} pick={setSide} />
              {used.includes(side) && <p>{t('extend_row')}</p>}
            </>
          )}
          <button className="primary wide" disabled={!ip || (!hostOnly && !side)} onClick={start}>
            {hostOnly ? t('start') : t('create_invite')}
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
      <h2 id="dialog-title">{t('waiting')}</h2>
      <p>{t('web_invite')}</p>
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
        title={t('web_code')}
      >
        {code}
        {copied ? <Check /> : <Copy />}
      </button>
      <p>
        {s.locator && (
          <>
            {t('host_address', s.address)}
            <br />
          </>
        )}
        {t('web_expires', s.invite && sideLabel(s.invite), s.remaining)}
      </p>
      <button className="wide" onClick={close}>
        {t('cancel_invite')}
      </button>
    </>
  )
}

export function Pair({ s, send, close }: Closeable) {
  const p = s.pair!
  return (
    <>
      <h2 id="dialog-title">{t(p.upgrading ? 'upgrade_pair' : 'compare')}</h2>
      <p>
        <b dir="auto">{p.peer.name}</b> · {p.peer.os}
      </p>
      <p>
        {t(s.role === 'receiver' ? 'client_privilege' : 'host_privilege')}{' '}
        {t(p.upgrading ? 'upgrade_hint' : 'compare_hint')}
      </p>
      <div className="code" dir="ltr">
        {p.code}
      </div>
      <div className="dialog-actions">
        <button onClick={close}>{t('cancel')}</button>
        <button
          className="primary"
          disabled={p.approved}
          onClick={() => send({ action: 'approve', code: p.code })}
        >
          <ShieldCheck />
          {p.approved ? t('waiting_confirmation') : t('web_approve')}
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
        {d.os} · {d.w} × {d.h} · {d.online ? t('online') : t('offline')}
      </p>
      <h3>{t('position')}</h3>
      <Direction
        current={d.side}
        pick={async (side) => {
          if (await send({ action: 'layout', side, id: d.id })) close()
        }}
      />
      <p>{t('swap_tip')}</p>
      <h3>{t('identity_hash')}</h3>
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
        {confirm ? t('remove_trust') : t('remove_device')}
      </button>
    </>
  )
}

function CopyAddress({ addr }: { addr: string }) {
  const [copied, set] = useState(false)
  return (
    <button
      className="net-row"
      title={t('copy_ip')}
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
export function Settings({ s, send, close, guide }: Closeable & { guide: () => void }) {
  const [name, setName] = useState(s.local.name)
  const [network, setNetwork] = useState(false)
  const idle = s.role === 'idle'
  return (
    <>
      <h2 id="dialog-title">{t('local_settings')}</h2>
      <div className="segmented settings-pages" role="group" aria-label={t('settings')}>
        <button aria-pressed={!network} onClick={() => setNetwork(false)}>
          {t('configure')}
        </button>
        <button aria-pressed={network} onClick={() => setNetwork(true)}>
          {t('address_more')}
        </button>
      </div>
      {network && (
        <div className="network-header">
          <h3>{t('addresses')}</h3>
          <button onClick={() => send({ action: 'refresh' })}>
            <RefreshCw />
            {t('refresh')}
          </button>
        </div>
      )}
      <div className="settings-scroll" key={String(network)}>
        {!network && (
          <>
            <LanguagePicker s={s} send={send} />
            <h3>{t('link_motion')}</h3>
            <div className="segmented link-options" role="group" aria-label={t('link_motion')}>
              {(['breathe', 'static', 'traffic'] as const).map((effect) => (
                <button
                  type="button"
                  key={effect}
                  aria-pressed={effect === s.link_effect}
                  onClick={() => send({ action: 'linkEffect', link_effect: effect })}
                >
                  {t(`link_${effect}`)}
                </button>
              ))}
            </div>
            <p>{t(`link_${s.link_effect}_hint`)}</p>
            <button
              type="button"
              className="retry-switch"
              role="switch"
              aria-checked={s.retry}
              onClick={() => send({ action: 'retry', retry: !s.retry })}
            >
              {t('retry_connection')}
              <span aria-hidden="true" />
            </button>
            {idle && (
              <button className="guide-link" onClick={guide}>
                <CircleHelp />
                {t('replay')}
              </button>
            )}
            <label>
              {t('device_name')}
              <input
                value={name}
                disabled={!idle}
                maxLength={32}
                onChange={(e) => setName(e.target.value)}
              />
            </label>
            {!idle && (
              <p>
                {s.address} · {t('stop_to_edit')}
              </p>
            )}
            {idle && name !== s.local.name && (
              <button
                className="primary wide"
                onClick={async () => {
                  if (await send({ action: 'rename', name })) close()
                }}
              >
                {t('save_name')}
              </button>
            )}
          </>
        )}
        {network && (
          <>
            {!s.addresses.length && <p>{t('unavailable')}</p>}
            {s.addresses.map((a) => (
              <CopyAddress key={a} addr={a} />
            ))}
            {s.hosts.length > 0 && (
              <>
                <h3>{t('trusted_hosts')}</h3>
                {s.hosts.map((addr) => (
                  <div key={addr} className="host-row">
                    {addr}
                    <button disabled={!idle} onClick={() => send({ action: 'forgetHost', addr })}>
                      {t('forget')}
                    </button>
                  </div>
                ))}
              </>
            )}
            <h3>{t('security')}</h3>
            <p className="preserve">{t('security_details')}</p>
            <p>{t('network_trust_tip')}</p>
          </>
        )}
        {!network && (
          <>
            <h3>{t('follow_guide')}</h3>
            <p>{t('smart_explain')}</p>
            <p>{t('click_explain')}</p>
            <p>{t('always_explain')}</p>
            <h3>{t('keys')}</h3>
            <p>
              <kbd>F11</kbd> {t('pick_key')}
              <br />
              <kbd>F12</kbd> {t('return_home')}
            </p>
            <p>{t('web_settings')}</p>
          </>
        )}
      </div>
      <button className="wide" onClick={() => send({ action: 'quit' })}>
        {t('quit_app')}
      </button>
    </>
  )
}
