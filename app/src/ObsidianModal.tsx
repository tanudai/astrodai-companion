import { useEffect, useState } from 'react';
import { api, isProblem, type Status } from './api';
import { STRINGS, type Lang } from './strings';

export function ObsidianVaultPanel({ status, lang, refresh, onDone }: { status: Status; lang: Lang; refresh: () => void; onDone?: () => void }) {
  const t = STRINGS[lang];
  const s = status.settings!;
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const detected = status.detected_vaults ?? [];
  const defaultNew = status.default_new_vault ?? '';

  const choose = async (path: string | null, create: boolean) => {
    setBusy(true); setErr('');
    try {
      await api.setObsidianVault(path, create);
      if (path) {
        await api.openObsidian();
        await new Promise((r) => setTimeout(r, 1200));
      }
      refresh();
      onDone?.();
    } catch (e) {
      setErr(isProblem(e) ? e.what : String(e));
      refresh();
    } finally {
      setBusy(false);
    }
  };

  const pickFolder = async () => {
    setBusy(true); setErr('');
    try {
      const folder = await api.pickObsidianFolder();
      if (folder) await choose(folder, false);
    } catch (e) {
      setErr(isProblem(e) ? e.what : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="vault-panel">
      <p className="muted small">{t.vaultGuideNote}</p>
      <div className="vault-current">
        <span className="muted small">{t.vaultCurrent}</span>
        <code>{status.vault}</code>
      </div>

      <div className="vault-actions">
        <button className="primary" disabled={busy || !defaultNew} onClick={() => choose(defaultNew, true)}>
          {t.vaultCreateNew}
        </button>
        <button disabled={busy} onClick={pickFolder}>
          {t.vaultChooseFolder}
        </button>
        {s.vault_path && (
          <button className="quiet" disabled={busy} onClick={() => choose(null, false)}>
            {t.vaultUsePerChart}
          </button>
        )}
      </div>

      {detected.length > 0 && (
        <div className="vault-detected">
          <span className="muted small">{t.vaultDetected}</span>
          <ul className="list">
            {detected.map((v) => {
              const active = s.vault_path === v.path;
              return (
                <li key={v.path} className={active ? 'chosen' : ''}>
                  <div className="row between">
                    <div>
                      <strong>{v.name}</strong>
                      <div className="muted small">{v.path}</div>
                    </div>
                    {active ? (
                      <span className="badge badge--accent">✓ {t.vaultConnected}</span>
                    ) : (
                      <button disabled={busy} onClick={() => choose(v.path, false)}>{t.vaultConnect}</button>
                    )}
                  </div>
                </li>
              );
            })}
          </ul>
        </div>
      )}

      {err && <p className="err" role="alert">{err}</p>}
    </div>
  );
}

export function ObsidianModal({ status, lang, refresh, onClose }: { status: Status; lang: Lang; refresh: () => void; onClose: () => void }) {
  const t = STRINGS[lang];
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose(); };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);
  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="obsidian-modal-title" onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal-card">
        <div className="row between">
          <h2 id="obsidian-modal-title">{t.vaultSetting}</h2>
          <button className="quiet" onClick={onClose}>{t.cancel}</button>
        </div>
        <ObsidianVaultPanel status={status} lang={lang} refresh={refresh} onDone={onClose} />
      </div>
    </div>
  );
}
