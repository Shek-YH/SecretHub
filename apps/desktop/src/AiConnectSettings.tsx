import { useEffect, useState } from 'react';
import { backend, isTauriRuntime, type ConnectItem, type ConnectStatus } from './lib/backend';
import type { getTranslation } from './i18n/translations';

type Translation = ReturnType<typeof getTranslation>;

function itemLabel(t: Translation, id: string): string {
  if (id === 'claude-code') return t.aiConnect.claudeCode;
  if (id === 'claude-desktop') return t.aiConnect.claudeDesktop;
  if (id === 'cursor') return t.aiConnect.cursor;
  if (id === 'sidecar') return t.aiConnect.sidecar;
  if (id.startsWith('skill:')) return `${t.aiConnect.skills} · ${id.slice(6)}`;
  return id;
}

const CONNECTED_EVENT = 'secrethub:ai-connected';

/** Shared state for the connect flow, used by the home bar and the settings block. */
function useAiConnect() {
  const [status, setStatus] = useState<ConnectStatus | null>(null);
  const [items, setItems] = useState<ConnectItem[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    const load = () => { backend.aiConnectStatus().then((next) => { if (!cancelled) setStatus(next); }).catch((reason) => { if (!cancelled) setError(String(reason)); }); };
    load();
    // The home bar and the settings block are both mounted; a connect in one refreshes the other.
    window.addEventListener(CONNECTED_EVENT, load);
    return () => { cancelled = true; window.removeEventListener(CONNECTED_EVENT, load); };
  }, []);
  async function connect() {
    setBusy(true);
    setError('');
    try {
      setItems(await backend.aiConnect());
      setStatus(await backend.aiConnectStatus());
      window.dispatchEvent(new Event(CONNECTED_EVENT));
    } catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }
  return { status, items, busy, error, connect };
}

/** Home-page bar so the MCP/skill install entry is visible without opening Settings. */
export function AiConnectBar({ t }: { t: Translation }) {
  const { status, items, busy, error, connect } = useAiConnect();
  if (!isTauriRuntime() || !status) return null;
  // A connection made by an older app version points at an outdated sidecar, so it needs redoing.
  const upToDate = status.connectedVersion !== null && status.connectedVersion === status.appVersion;
  const failed = items.filter((item) => item.status === 'failed').length;
  const message = items.length > 0
    ? (failed > 0 ? t.aiConnect.barSomeFailed.replace('{n}', String(failed)) : t.aiConnect.barDone)
    : upToDate ? t.aiConnect.connectedAt.replace('{version}', status.appVersion)
      : status.connectedVersion ? t.aiConnect.barOutdated : t.aiConnect.barNotConnected;
  return <section className={`ai-connect-bar${upToDate ? ' connected' : ''}`} aria-label={t.aiConnect.title}>
    <div className="ai-connect-copy"><strong>{t.aiConnect.title}</strong><span>{message}</span>{!status.sidecarFound && <span className="form-error">{t.aiConnect.sidecarMissing}</span>}{error && <span className="form-error" role="alert">{error}</span>}</div>
    <button className={upToDate ? 'secondary-button' : 'primary-button'} disabled={busy || !status.sidecarFound} onClick={() => void connect()}>{busy ? t.aiConnect.connecting : upToDate ? t.aiConnect.reconnect : t.aiConnect.button}</button>
  </section>;
}

/** Settings block that connects the bundled MCP server and skills to the user's AI tools. */
export function AiConnectSettings({ t }: { t: Translation }) {
  const { status, items, busy, error, connect } = useAiConnect();
  if (!isTauriRuntime()) return <section className="catalog-settings" aria-label={t.aiConnect.title}><h3>{t.aiConnect.title}</h3><div className="model-empty">{t.aiConnect.desktopOnly}</div></section>;
  const statusText = (value: ConnectItem['status']) => value === 'connected' ? t.aiConnect.connected : value === 'skipped' ? t.aiConnect.skipped : t.aiConnect.failed;
  return <section className="catalog-settings" aria-label={t.aiConnect.title}>
    <h3>{t.aiConnect.title}</h3>
    <p className="cap-hint">{t.aiConnect.hint}</p>
    <div className="setting-row"><span>{status?.connectedVersion ? t.aiConnect.connectedAt.replace('{version}', status.connectedVersion) : t.aiConnect.notConnected}</span>{status && !status.sidecarFound && <strong>{t.aiConnect.sidecarMissing}</strong>}</div>
    {items.map((item) => <div className="setting-row" key={item.id}><span>{itemLabel(t, item.id)}</span><strong className={item.status === 'failed' ? 'form-error' : undefined}>{statusText(item.status)}{item.detail ? ` · ${item.detail}` : ''}</strong></div>)}
    <div className="settings-footer"><button className="secondary-button" disabled={busy} onClick={() => void connect()}>{busy ? t.aiConnect.connecting : t.aiConnect.button}</button>{error && <span className="form-error" role="alert">{error}</span>}</div>
  </section>;
}
