import { Component, type ReactNode, useCallback, useEffect, useRef, useState } from 'react';
import { api, fileBase64, isProblem, type InstallOutcome, type Tool, type Action, type Answer, type Birth, type Change, type Problem, type Provider, type Reading, type Settings, type Status } from './api';
import { LANGUAGE_NAME, LIBRARY, STRINGS, type Lang } from './strings';
import { Markdown } from './markdown';
import { card } from './share';
import { DiyView } from './DiyView';
import { ObsidianModal, ObsidianVaultPanel } from './ObsidianModal';
import type { Commands, Home, Period } from './api';

type IconName = 'star' | 'ask' | 'saved' | 'diy' | 'obsidian' | 'addons' | 'settings';
function Icon({ name }: { name: IconName }) {
  const p = { width: 16, height: 16, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.9, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, 'aria-hidden': true };
  switch (name) {
    case 'star': return <svg {...p}><path d="M12 3v18M3 12h18M5.6 5.6l12.8 12.8M18.4 5.6L5.6 18.4" /></svg>;
    case 'ask': return <svg {...p}><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" /></svg>;
    case 'saved': return <svg {...p}><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20" /><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z" /></svg>;
    case 'diy': return <svg {...p}><path d="M12 2l2.4 7.2L22 12l-7.6 2.8L12 22l-2.4-7.2L2 12l7.6-2.8z" /></svg>;
    case 'obsidian': return <svg {...p}><polygon points="12 2 19 8.5 16 21 6 19 4 9.5 12 2" /></svg>;
    case 'addons': return <svg {...p}><rect x="3" y="3" width="7" height="7" rx="1.5" /><rect x="14" y="3" width="7" height="7" rx="1.5" /><rect x="3" y="14" width="7" height="7" rx="1.5" /><rect x="14" y="14" width="7" height="7" rx="1.5" /></svg>;
    case 'settings': return <svg {...p}><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" /></svg>;
  }
}

const LORD: Record<string, [string, string]> = { Ke: ['Ketu', 'केतु'], Ve: ['Venus', 'शुक्र'], Su: ['Sun', 'सूर्य'], Mo: ['Moon', 'चंद्र'], Ma: ['Mars', 'मंगल'], Ra: ['Rahu', 'राहु'], Ju: ['Jupiter', 'गुरु'], Sa: ['Saturn', 'शनि'], Me: ['Mercury', 'बुध'] };
const lordName = (c: string, lang: Lang) => (LORD[c] ? LORD[c][lang === 'hi' ? 1 : 0] : c);
const monthYear = (s: string, lang: Lang) => new Date(s.slice(0, 10) + 'T00:00:00').toLocaleDateString(lang === 'hi' ? 'hi-IN' : 'en-GB', { month: 'short', year: 'numeric' });
const span = (p: Period, lang: Lang) => `${monthYear(p.start, lang)} – ${monthYear(p.end, lang)}`;
const lastLord = (p: Period) => p.lords[p.lords.length - 1];
/** The same wording as core timing::question_for, so a tap asks a plain question. */
function questionFor(p: Period, lang: Lang) {
  const n = lordName(lastLord(p), lang), m = lordName(p.lords[0], lang), sp = span(p, lang);
  if (lang === 'hi') return p.lords.length === 1 ? `मेरी ${n} महादशा (${sp}) का मेरे लिए क्या अर्थ है?` : `${m} महादशा में मेरी ${n} अंतर्दशा (${sp}) का मेरे लिए क्या अर्थ है?`;
  return p.lords.length === 1 ? `What does my ${n} main period (${sp}) mean for me?` : `What does my ${n} sub-period within the ${m} main period (${sp}) mean for me?`;
}

/** Licensed home (plan DS-2): Today, then the timeline, then the question box. */
function HomeTop({ home, lang, onAsk }: { home: Home; lang: Lang; onAsk: (q: string) => void }) {
  const t = STRINGS[lang];
  const d = home.today;
  const [open, setOpen] = useState<'main' | 'sub'>('sub');
  const isNow = (p: Period) => p.start <= `${d.date} 12:00` && `${d.date} 12:00` < p.end;
  const row = (label: string, p: Period | null, extra = '') => p && <li><span className="muted small">{label}</span> <button className="link" onClick={() => onAsk(questionFor(p, lang))}>{lordName(lastLord(p), lang)}</button> <span className="muted small">{span(p, lang)}{extra}</span></li>;
  const items = open === 'main' ? home.mains : home.subs;
  const strip = useRef<HTMLOListElement>(null);
  // Open on "you are here" (it can sit far along the strip).
  useEffect(() => { const now = strip.current?.querySelector<HTMLElement>('li.now'); if (now && strip.current) strip.current.scrollLeft = now.offsetLeft - strip.current.clientWidth / 2 + now.clientWidth / 2; }, [open, items.length]);
  return (
    <section className="home">
      <div className="today">
        <h2>{t.todayTitle}</h2>
        <ul>
          {row(t.mainPeriod, d.main)}
          {row(t.subPeriod, d.sub, d.days_into_sub != null && d.days_left_in_sub != null ? ` · ${t.dayOf.replace('{a}', String(d.days_into_sub + 1)).replace('{b}', String(d.days_into_sub + d.days_left_in_sub))}` : '')}
          {row(t.smallerPeriod, d.smaller)}
          {row(t.nextSub, d.next_sub)}
        </ul>
        <p className="muted small">{t.fromFile}</p>
      </div>
      <div className="timeline">
        <div className="row between"><h2>{t.timelineTitle}</h2>
          <div role="tablist" className="tabs">
            <button role="tab" aria-selected={open === 'sub'} className={open === 'sub' ? 'on' : ''} onClick={() => setOpen('sub')}>{t.subPeriod}</button>
            <button role="tab" aria-selected={open === 'main'} className={open === 'main' ? 'on' : ''} onClick={() => setOpen('main')}>{t.mainPeriod}</button>
          </div>
        </div>
        <p className="muted small">{t.timelineNote}</p>
        <ol className="periods" ref={strip}>
          {items.map((p) => (
            <li key={p.lords.join('/') + p.start} className={isNow(p) ? 'now' : ''}>
              <button onClick={() => onAsk(questionFor(p, lang))} aria-current={isNow(p) ? 'date' : undefined}>
                <strong>{lordName(lastLord(p), lang)}</strong>
                <span className="small">{span(p, lang)}</span>
                {isNow(p) && <span className="here">{t.youAreHere}</span>}
              </button>
            </li>
          ))}
        </ol>
      </div>
    </section>
  );
}

const errText = (e: unknown) => (e instanceof Error ? e.message : typeof e === 'string' ? e : JSON.stringify(e));

const langOf = (s: Settings | null | undefined): Lang => (s?.language === 'Hindi' ? 'hi' : 'en');
const PROVIDER_NAME: Record<Provider, string> = { claude: 'Claude Code', codex: 'Codex (ChatGPT)' };

/** Celestial orbital loader for initial load, AI thinking, and file import. */
function Loader({ label, size = 'md' }: { label?: string; size?: 'sm' | 'md' | 'lg' }) {
  return (
    <span className={`loader loader--${size}`} role="status">
      <svg className="loader__svg" viewBox="0 0 40 40" aria-hidden="true">
        <circle className="loader__ring" cx="20" cy="20" r="17" />
        <circle className="loader__ring loader__ring--inner" cx="20" cy="20" r="11" />
        <path className="loader__star" d="M20 6v28M6 20h28M10.1 10.1l19.8 19.8M29.9 10.1L10.1 29.9" />
        <circle className="loader__core" cx="20" cy="20" r="2.6" />
      </svg>
      {label && <span className="loader__label">{label}</span>}
    </span>
  );
}

/** Opens a file picker for a paid chart (.pdf or .md) and imports it immediately. */
function ConnectFileButton({ lang, language, provider, onImported, label, className = '', upgradeFrom, compact = false }: { lang: Lang; language: string; provider: Provider; onImported: () => void; label?: string; className?: string; upgradeFrom?: string; compact?: boolean }) {
  const t = STRINGS[lang];
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const pick = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    e.target.value = '';
    if (!f) return;
    setBusy(true); setErr(null);
    try { await api.importFile(await fileBase64(f), language, provider, upgradeFrom); onImported(); }
    catch (ex) { setErr(isProblem(ex) ? ex.what : `${t.unexpected} ${errText(ex)}`); }
    finally { setBusy(false); }
  };
  return (
    <>
      <input ref={input} type="file" accept=".pdf,.md,application/pdf,text/markdown" hidden disabled={busy} onChange={pick} />
      <button type="button" className={className} disabled={busy} onClick={() => input.current?.click()}>
        {busy ? <Loader size="sm" label={compact ? undefined : t.reading} /> : (label ?? t.connectFile)}
      </button>
      {err && <span className="err" role="alert">{err}</span>}
    </>
  );
}

function orderCompleteUrl(birth?: Birth | null): string {
  const q = new URLSearchParams({ file: 'complete', ref: 'companion' });
  if (birth) {
    if (birth.name.trim()) q.set('name', birth.name.trim());
    if (birth.date) q.set('birthDate', birth.date);
    if (birth.time) q.set('birthTime', birth.time);
    if (birth.town.trim()) q.set('birthPlace', birth.town.trim());
  }
  return `https://astrodai.com/order/?${q.toString()}`;
}

/** One fixed installer (Setup screen): command shown first, then Install → live output, Stop,
 *  result. No typing; the recipe lives in the app (core install.rs). */
function InstallBox({ tool, lang, fallback, onDone }: { tool: Tool; lang: Lang; fallback: string; onDone: () => void }) {
  const t = STRINGS[lang];
  const [cmd, setCmd] = useState('');
  const [lines, setLines] = useState<string[]>([]);
  const [running, setRunning] = useState(false);
  const [out, setOut] = useState<InstallOutcome | null>(null);
  const [copied, setCopied] = useState(false);
  useEffect(() => { api.installRecipe(tool).then(setCmd).catch(() => {}); }, [tool]);
  useEffect(() => { const off = api.onInstall((which, l) => { if (which === tool) setLines((x) => [...x.slice(-199), l]); }); return () => { off.then((f) => f()); }; }, [tool]);
  const go = async () => {
    setRunning(true); setOut(null); setLines([]); setCopied(false);
    try { const r = await api.installTool(tool); setOut(r); if (r.ok) setTimeout(onDone, 800); }
    catch (e) { setOut({ ok: false, exit_code: null, cancelled: false, timed_out: false, not_started: true, tail: [errText(e)] }); }
    finally { setRunning(false); }
  };
  // Progress bars arrive as many lines; the log shows the last few, the newest line on top of it.
  const log = lines.filter((l) => !/^[#\s]*[\d.]+%$/.test(l)).slice(-8);
  const progress = [...lines].reverse().find((l) => /[\d.]+%$/.test(l));
  return (
    <div className="install">
      <p className="muted small">{t.installRuns}</p>
      <code className="cmd">{cmd || '…'}</code>
      <div className="row">
        {running ? <button onClick={() => api.stopInstall()}>{t.stop}</button> : !out?.ok && <button className="primary" onClick={go}>{t.installBtn}</button>}
        {running && <span className="muted small" role="status">{t.installing}{progress ? ` ${progress.replace(/^[#\s]+/, '')}` : ''}</span>}
        {out?.ok && <span role="status">✓ {t.installDone}</span>}
      </div>
      {(running || (out && !out.ok)) && log.length > 0 && <pre className="log" aria-live="polite">{log.join('\n')}</pre>}
      {out && !out.ok && (
        <div className="row" role="alert">
          <span className="err">{out.cancelled ? t.installStopped : out.not_started ? t.installNotStarted : t.installFailed.replace('{code}', out.timed_out ? 'time limit' : String(out.exit_code ?? '?'))}</span>
          <button className="quiet" onClick={async () => { await navigator.clipboard.writeText([cmd, ...lines].join('\n')); setCopied(true); }}>{copied ? '✓' : t.copyOutput}</button>
          <button className="link" onClick={() => api.open(fallback)}>{t.downloadPage}</button>
        </div>
      )}
    </div>
  );
}

const INSTALL_PAGE: Record<Tool, string> = { claude: 'https://code.claude.com/docs/en/setup', codex: 'https://developers.openai.com/codex/cli', obsidian: 'https://obsidian.md/download' };

/** Every problem shows what / why / fix, the help page, and the two AI help buttons (HELP-2). */
function ProblemCard({ problem, step, lang, provider = null, onFixed, connect }: { problem: Problem; step: string; lang: Lang; provider?: Provider | null; onFixed?: () => void; connect?: { language: string; provider: Provider; onImported: () => void; upgradeFrom?: string; birth?: Birth | null } }) {
  const t = STRINGS[lang];
  const [copied, setCopied] = useState(false);
  const [note, setNote] = useState('');
  const ACTION_LABEL: Record<Action, string> = { log_in: t.actLogIn, update: t.actUpdate, install: t.actInstall, get_obsidian: t.installObsidian, open_in_obsidian: t.openObsidian };
  const act = async (a: Action) => {
    try { const url = await api.fix(provider, a); if (url) await api.open(url); if (a === 'log_in' || a === 'update') setNote(t.finishInBrowser); }
    catch (e) { if (isProblem(e)) setNote(e.fix); }
  };
  const go = async (which: 'claude' | 'chatgpt' | 'copy') => {
    const h = await api.help(problem.code, step);
    if (which === 'copy') { await navigator.clipboard.writeText(h.prompt); setCopied(true); return; }
    await api.open(which === 'claude' ? h.claude : h.chatgpt);
  };
  return (
    <div className="problem" role="alert">
      <strong>{problem.what}</strong>{problem.detail && <span className="muted"> · {problem.detail}</span>}
      <p>{problem.why}</p>
      <p><b>{problem.fix}</b></p>
      {problem.code === 'free_limit_reached' && connect && (
        <div className="row">
          <ConnectFileButton lang={lang} language={connect.language} provider={connect.provider} upgradeFrom={connect.upgradeFrom} onImported={connect.onImported} className="primary" />
          <button onClick={() => api.open(orderCompleteUrl(connect.birth))}>{t.unlock}</button>
        </div>
      )}
      {(() => {
        const tool: Tool | null = problem.action === 'get_obsidian' ? 'obsidian' : problem.action === 'install' && provider ? provider : null;
        if (tool) return <InstallBox tool={tool} lang={lang} fallback={INSTALL_PAGE[tool]} onDone={onFixed ?? (() => {})} />;
        return problem.action && <div className="row"><button className="primary" onClick={() => act(problem.action!)}>{ACTION_LABEL[problem.action]}</button>{note && <span className="muted small">{note}</span>}</div>;
      })()}
      <div className="help">
        <span>{t.helpTitle}:</span>
        <button onClick={() => go('claude')}>{t.askClaude}</button>
        <button onClick={() => go('chatgpt')}>{t.askChatGPT}</button>
        <button className="quiet" onClick={() => go('copy')}>{copied ? '✓' : t.copyPrompt}</button>
        <button className="link" onClick={() => api.open(problem.help_url)}>{t.moreHelp}</button>
      </div>
    </div>
  );
}

/** Free mode's birth details (plan FREE-1). Checked here for quick hints; the Rust side checks again. */
function BirthForm({ lang, busy, onSubmit, onCancel, cancelLabel, initial }: { lang: Lang; busy: boolean; onSubmit: (b: Birth) => void; onCancel?: () => void; cancelLabel?: string; initial?: Birth }) {
  const t = STRINGS[lang];
  const [b, setB] = useState<Birth>(initial ?? { name: '', date: '', time: '', town: '' });
  const [unknown, setUnknown] = useState(initial ? initial.time.trim() === '' : false);
  const [tried, setTried] = useState(false);
  const bad = {
    date: !/^\d{4}-\d{2}-\d{2}$/.test(b.date) || b.date < '1900-01-01' || b.date > '2099-12-31',
    time: !unknown && !/^\d{2}:\d{2}$/.test(b.time),
    town: b.town.trim().length < 2 || b.town.trim().length > 120,
  };
  const ok = !bad.date && !bad.time && !bad.town;
  const set = (k: keyof Birth) => (e: React.ChangeEvent<HTMLInputElement>) => setB({ ...b, [k]: e.target.value });
  return (
    <form className="birth" onSubmit={(e) => { e.preventDefault(); setTried(true); if (ok) onSubmit({ ...b, time: unknown ? '' : b.time }); }} noValidate>
      <h2>{t.birthTitle}</h2>
      <p className="muted small">{t.birthNote}</p>
      <label className="field">{t.nameLabel}<input value={b.name} onChange={set('name')} autoComplete="off" /></label>
      <label className="field">{t.dateLabel}<input type="date" value={b.date} onChange={set('date')} min="1900-01-01" max="2099-12-31" aria-invalid={tried && bad.date} />{tried && bad.date && <span className="err">{t.errDate}</span>}</label>
      <label className="field">{t.timeLabel}<input type="time" value={b.time} onChange={set('time')} disabled={unknown} aria-invalid={tried && bad.time} />{tried && bad.time && <span className="err">{t.errTime}</span>}</label>
      <label className="check"><input type="checkbox" checked={unknown} onChange={(e) => setUnknown(e.target.checked)} /> {t.timeUnknown}</label>
      <label className="field">{t.townLabel}<input value={b.town} maxLength={120} onChange={set('town')} placeholder={t.townHint} aria-invalid={tried && bad.town} />{tried && bad.town && <span className="err">{t.errTown}</span>}</label>
      <div className="row end">
        {onCancel && <button type="button" disabled={busy} onClick={onCancel}>{cancelLabel ?? t.cancel}</button>}
        <button className="primary" disabled={busy}>{t.saveBirth}</button>
      </div>
    </form>
  );
}

function FirstRun({ status, onDone, refresh }: { status: Status; onDone: (sync?: boolean) => void; refresh: () => void }) {
  const [lang, setLang] = useState<Lang>('en');
  const [step, setStep] = useState(0);
  const [provider, setProvider] = useState<Provider | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [free, setFree] = useState(false);
  const [other, setOther] = useState('');
  const t = STRINGS[lang];
  const language = LANGUAGE_NAME[lang];
  const ready = status.ai.filter((a) => a.ok);

  const run = async (work: () => Promise<unknown>) => {
    setBusy(true); setProblem(null); setOther('');
    try { await work(); } catch (e) { if (isProblem(e)) setProblem(e); else setOther(errText(e)); } finally { setBusy(false); }
  };

  return (
    <main className="setup">
      <section className="card">
        <div className="steps-bar" aria-hidden="true">
          {[0, 1, 2].map((n) => <span key={n} className={n <= step ? 'on' : ''} />)}
        </div>
        <p className="muted small">{step + 1} / 3</p>
        {step === 0 && (<>
          <h1>{t.languageTitle}</h1>
          <p className="muted">{t.languageNote}</p>
          <div className="row">{(['en', 'hi'] as Lang[]).map((l) => <button key={l} className={l === lang ? 'primary' : ''} onClick={() => setLang(l)}>{STRINGS[l] === STRINGS.en ? 'English' : 'हिन्दी'}</button>)}</div>
          <div className="row end"><button className="primary" onClick={() => setStep(1)}>→</button></div>
        </>)}
        {step === 1 && (<>
          <h1>{t.setupTitle}</h1>
          <p className="muted">{t.setupNote}</p>
          <ul className="list">
            {status.ai.map((a) => (
              <li key={a.provider} className={provider === a.provider ? 'chosen' : ''}>
                <div className="row between">
                  <span><strong>{PROVIDER_NAME[a.provider]}</strong>{a.version && <span className="muted"> · {a.version}</span>}</span>
                  {a.ok ? <button className={provider === a.provider ? 'primary' : ''} onClick={() => setProvider(a.provider)}>{provider === a.provider ? t.ready : t.useThis}</button> : <span className="muted">—</span>}
                </div>
                {a.problem && <ProblemCard problem={a.problem} step="connect AI" lang={lang} provider={a.provider} onFixed={refresh} />}
              </li>
            ))}
            <li>
              <div className="row between"><strong>{t.obsidianRow}</strong>{status.obsidian_installed ? <span>✓ {t.obsidianHave}</span> : <span className="muted">—</span>}</div>
              {!status.obsidian_installed && status.obsidian_problem && <ProblemCard problem={status.obsidian_problem} step="install Obsidian" lang={lang} onFixed={refresh} />}
            </li>
          </ul>
          <p className="muted small">{t.privacy}</p>
          <div className="row end">
            <button onClick={() => setStep(0)}>{t.back}</button>
            <button onClick={refresh}>{t.recheck}</button>
            <button className="primary" disabled={(!provider && ready.length === 0) || !status.obsidian_installed} onClick={() => { if (!provider && ready[0]) setProvider(ready[0].provider); setStep(2); }}>→</button>
          </div>
        </>)}
        {step === 2 && provider && !free && (<>
          <h1>{t.startTitle}</h1>
          <label className="field">{t.fileLabel}
            <input type="file" accept=".pdf,.md,application/pdf,text/markdown" disabled={busy} onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) run(async () => { await api.importFile(await fileBase64(f), language, provider); onDone(true); }); }} />
          </label>
          {busy ? <Loader size="sm" label={t.reading} /> : <p className="muted small">{t.fileNote}</p>}
          <hr />
          <p className="muted">{t.freeNote}</p>
          <div className="row between">
            <button disabled={busy} onClick={() => { setProblem(null); setOther(''); setStep(1); }}>{t.back}</button>
            <button disabled={busy} onClick={() => { setProblem(null); setOther(''); setFree(true); }}>{t.continueFree}</button>
          </div>
          {problem && <ProblemCard problem={problem} step="chart file" lang={lang} />}
          {other && <p className="err" role="alert">{t.unexpected} {other}</p>}
        </>)}
        {step === 2 && provider && free && (<>
          <BirthForm lang={lang} busy={busy} onCancel={() => { setFree(false); setProblem(null); setOther(''); }} cancelLabel={t.back} onSubmit={(b) => run(async () => { await api.continueFree(language, provider, b); onDone(); })} />
          {problem && <ProblemCard problem={problem} step="birth details" lang={lang} />}
          {other && <p className="err" role="alert">{t.unexpected} {other}</p>}
        </>)}
        {step === 2 && !provider && <p className="muted">…</p>}
      </section>
    </main>
  );
}

function AskView({ mode, lang, language, refresh, onSync, provider, other, birth, currentFolder, initialQuestion, onClearInitial }: { mode: 'free' | 'licensed'; lang: Lang; language: string; refresh: () => void; onSync: () => void; provider: Provider; other: Provider | null; birth?: Birth | null; currentFolder?: string; initialQuestion?: string; onClearInitial?: () => void }) {
  const t = STRINGS[lang];
  const [question, setQuestion] = useState(initialQuestion ?? '');
  const [asked, setAsked] = useState('');
  const [progress, setProgress] = useState('');
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [busy, setBusy] = useState(false);
  const [home, setHome] = useState<Home | null>(null);
  const [slashIdx, setSlashIdx] = useState(0);
  const box = useRef<HTMLTextAreaElement>(null);
  const answerRef = useRef<HTMLDivElement>(null);
  const [cmds, setCmds] = useState<Commands>({ shortcuts: [], skills: [] });
  useEffect(() => {
    if (initialQuestion) {
      setQuestion(initialQuestion);
      box.current?.focus();
      onClearInitial?.();
    }
  }, [initialQuestion, onClearInitial]);
  useEffect(() => { api.commands().then(setCmds).catch(() => {}); }, [mode, provider]);
  // "/" menu: shown while the first word is being typed (closes once a space follows).
  const slash = !/\s$/.test(question) ? /^\/([\w:-]*)$/.exec(question.trimStart()) : null;
  const match = (c: { name: string }) => !slash || c.name.startsWith(slash[1]);
  const visibleShortcuts = slash ? cmds.shortcuts.filter(match).slice(0, 8) : [];
  const visibleSkills = slash ? cmds.skills.filter(match).slice(0, 12) : [];
  const visibleCmds = [...visibleShortcuts, ...visibleSkills];
  useEffect(() => { setSlashIdx(0); }, [question]);
  const pick = (name: string) => { setQuestion(`/${name} `); box.current?.focus(); };
  useEffect(() => { if (answer) answerRef.current?.scrollIntoView({ behavior: 'smooth', block: 'start' }); }, [answer]);
  useEffect(() => { if (mode === 'licensed') api.home().then(setHome).catch(() => setHome(null)); else setHome(null); }, [mode]);

  useEffect(() => { const off = api.onProgress((text) => setProgress(text)); return () => { off.then((f) => f()); }; }, []);

  const run = useCallback(async (q: string) => {
    if (!q.trim() || busy) return;
    setBusy(true); setAnswer(null); setProgress(''); setAsked(q.trim());
    try { setAnswer(await api.ask(q.trim())); setQuestion(''); refresh(); }
    catch (e) { setAnswer({ text: isProblem(e) ? null : `${t.unexpected} ${errText(e)}`, usage: null, saved: null, incomplete: false, problem: isProblem(e) ? e : null }); }
    finally { setBusy(false); }
  }, [busy, refresh, t]);
  const send = useCallback(() => run(question), [run, question]);
  // Plan limit: re-ask the same question with the other AI, if it passed its check (plan S2-5).
  const switchAndRetry = async () => {
    if (!other || busy) return;
    try { await api.setProvider(other); refresh(); await run(asked); }
    catch (e) { setAnswer({ text: isProblem(e) ? null : `${t.unexpected} ${errText(e)}`, usage: null, saved: null, incomplete: false, problem: isProblem(e) ? e : null }); }
  };
  const onImported = () => { refresh(); onSync(); };

  const onKey = (e: React.KeyboardEvent) => {
    if (slash && visibleCmds.length > 0) {
      if (e.key === 'ArrowDown') { e.preventDefault(); setSlashIdx((i) => (i + 1) % visibleCmds.length); return; }
      if (e.key === 'ArrowUp') { e.preventDefault(); setSlashIdx((i) => (i - 1 + visibleCmds.length) % visibleCmds.length); return; }
      if (e.key === 'Enter' && !e.metaKey && !e.ctrlKey) { e.preventDefault(); pick(visibleCmds[slashIdx]?.name ?? visibleCmds[0].name); return; }
      if (e.key === 'Escape') { e.preventDefault(); setQuestion(''); return; }
    }
    if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') { e.preventDefault(); send(); }
    if (e.key === 'Escape' && busy) api.stop();
  };

  return (
    <section className="ask" onKeyDown={onKey}>
      {home && <HomeTop home={home} lang={lang} onAsk={(q) => { setQuestion(q); box.current?.focus(); }} />}
      <div className="askbox">
        <div className="askinput">
          <textarea ref={box} value={question} onChange={(e) => setQuestion(e.target.value)} placeholder={t.askPlaceholder} rows={3} aria-label={t.askPlaceholder} />
          {slash && visibleCmds.length > 0 && (
            <div className="slash" role="listbox">
              {visibleShortcuts.length > 0 && <p className="group">{t.fromChart}</p>}
              {visibleShortcuts.map((c, idx) => <button key={'s' + c.name} role="option" aria-selected={idx === slashIdx} className={idx === slashIdx ? 'on' : ''} onClick={() => pick(c.name)}><code>/{c.name}</code> <span className="muted small">{c.description}</span></button>)}
              {visibleSkills.length > 0 && <p className="group">{t.yourSkills.replace('{ai}', PROVIDER_NAME[provider])} <span className="muted small">· {t.skillNote.replace('{ai}', PROVIDER_NAME[provider])}</span></p>}
              {visibleSkills.map((c, idx) => { const pos = visibleShortcuts.length + idx; return <button key={'k' + c.name} role="option" aria-selected={pos === slashIdx} className={pos === slashIdx ? 'on' : ''} onClick={() => pick(c.name)}><code>/{c.name}</code> <span className="muted small">{c.description}</span></button>; })}
            </div>
          )}
        </div>
        <div className="row between">
          <span className="muted small">{t.shortcuts}</span>
          {busy ? <button onClick={() => api.stop()}>{t.stop}</button> : <button className="primary" disabled={!question.trim()} onClick={send}>{t.askButton}</button>}
        </div>
      </div>
      {mode === 'free' && (
        <div className="note freebar">
          {birth && <div className="muted small">{birth.date} · {birth.time || t.birthTimeUnknown} · {birth.town}</div>}
          <span>{t.freeNote}</span>
          <div className="row">
            <ConnectFileButton lang={lang} language={language} provider={provider} upgradeFrom={currentFolder} onImported={onImported} className="primary" />
            <button className="link" onClick={() => api.open(orderCompleteUrl(birth))}>{t.unlock}</button>
          </div>
        </div>
      )}
      <LifeNotes lang={lang} />
      {busy && (
        <div className="answer is-loading">
          <p className="muted">{asked}</p>
          <Loader size="md" label={progress || t.working} />
          <div className="skeleton" aria-hidden="true"><span /><span /><span /></div>
        </div>
      )}
      {!busy && answer && (
        <div className="answer" ref={answerRef}>
          <p className="muted">{asked}</p>
          {answer.text && <div className="text" aria-live="polite"><Markdown text={answer.text} onLink={(u) => api.open(u)} /></div>}
          {answer.incomplete && answer.text && answer.problem?.code !== 'ai_stopped' && <p className="muted small">{t.incomplete}</p>}
          {answer.saved && <p className="muted small">✓ {t.savedTo} · {t.usage}: {answer.usage ? `${answer.usage.input_tokens + answer.usage.cached_input_tokens} in / ${answer.usage.output_tokens} out${answer.usage.cost_usd != null ? ` · ~$${answer.usage.cost_usd.toFixed(2)} list` : ''}` : t.notReported}</p>}
          {answer.problem?.code === 'ai_stopped' ? <p className="muted small">{t.stopped}</p> : answer.problem && <ProblemCard problem={answer.problem} step="asking" lang={lang} connect={{ language, provider, onImported, upgradeFrom: currentFolder, birth }} />}
          {answer.problem?.code === 'ai_usage_limit' && other && <div className="row"><button className="primary" onClick={switchAndRetry}>{t.askWithOther.replace('{ai}', PROVIDER_NAME[other])}</button></div>}
        </div>
      )}
      {!busy && (
        <details className="library" open={mode === 'free' && !answer}>
          <summary><h2>{t.libraryTitle}</h2></summary>
          <p className="muted">{t.libraryNote}</p>
          {LIBRARY[lang].map((g) => (
            <div key={g.area}><h3>{g.area}</h3><div className="chips">{g.questions.map((q) => <button key={q} className="chip" onClick={() => { setQuestion(q); box.current?.focus(); }}>{q}</button>)}</div></div>
          ))}
        </details>
      )}
    </section>
  );
}

/** Dated notes about the person's life, sent with every question (plan E3). */
function LifeNotes({ lang }: { lang: Lang }) {
  const t = STRINGS[lang];
  const [notes, setNotes] = useState<string[]>([]);
  const [text, setText] = useState('');
  useEffect(() => { api.lifeNotes().then(setNotes); }, []);
  const add = async () => { if (text.trim()) { setNotes(await api.addLifeNote(text.trim())); setText(''); } };
  return (
    <details className="life">
      <summary>{t.lifeTitle}{notes.length ? ` (${notes.length})` : ''}</summary>
      <p className="muted small">{t.lifeNote}</p>
      {notes.length > 0 && <ul className="notes">{[...notes].reverse().slice(0, 5).map((n) => <li key={n}>{n}</li>)}</ul>}
      <div className="row"><input value={text} onChange={(e) => setText(e.target.value)} placeholder={t.lifePlaceholder} onKeyDown={(e) => { if (e.key === 'Enter') add(); }} /><button onClick={add} disabled={!text.trim()}>{t.lifeAdd}</button></div>
    </details>
  );
}

function ReadingsView({ lang }: { lang: Lang }) {
  const [items, setItems] = useState<Reading[]>([]);
  const [open, setOpen] = useState<string | null>(null);
  const [shared, setShared] = useState<string | null>(null);
  const [failed, setFailed] = useState('');
  useEffect(() => { api.readings().then(setItems).catch((e) => setFailed(errText(e))); }, []);
  if (!items.length) return <p className="muted pad">{failed ? `${STRINGS[lang].unexpected} ${failed}` : STRINGS[lang].noReadings}</p>;
  return (
    <section className="readings">
      {failed && <p className="err" role="alert">{STRINGS[lang].shareFailed} {failed}</p>}
      {items.map((r) => {
        const title = /question: "(.*)"/.exec(r.text)?.[1]?.replace(/\\"/g, '"') ?? r.file.replace(/\.md$/, '');
        return (
        <article key={r.file} className="reading">
          <div className="row between">
            <button className="link" aria-expanded={open === r.file} onClick={() => setOpen(open === r.file ? null : r.file)}>{title}</button>
            <button onClick={async () => { try {
              setFailed('');
              const q = /question: "(.*)"/.exec(r.text)?.[1]?.replace(/\\"/g, '"') ?? r.file.replace(/\.md$/, '').slice(11);
              const body = r.text.replace(/^---[\s\S]*?\n---\n/, '').replace(/^## .*\n/, '');
              const path = await api.saveShare(r.file.replace(/\.md$/, ''), await card(q, body));
              setShared(r.file); await api.reveal(path).catch(() => {});
            } catch (e) { setFailed(isProblem(e) ? e.what : errText(e)); } }}>{shared === r.file ? `✓ ${STRINGS[lang].shared}` : STRINGS[lang].share}</button>
          </div>
          {open === r.file && <Markdown text={r.text.replace(/^---[\s\S]*?\n---\n/, '')} onLink={(u) => api.open(u)} />}
        </article>
        );
      })}
    </section>
  );
}

function DiagButton({ lang }: { lang: Lang }) {
  const t = STRINGS[lang];
  const [done, setDone] = useState(false);
  return <button onClick={async () => { try { await navigator.clipboard.writeText(await api.diagnostics()); setDone(true); } catch { /* clipboard or diagnostics failed */ } }}>{done ? `✓ ${t.copied}` : t.copyDiagnostics}</button>;
}

function SettingsView({ status, lang, refresh, onSync }: { status: Status; lang: Lang; refresh: () => void; onSync: () => void }) {
  const t = STRINGS[lang];
  const s = status.settings!;
  const [adding, setAdding] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [other, setOther] = useState('');
  const [editing, setEditing] = useState<{ folder: string; label: string } | null>(null);
  const [editingBirth, setEditingBirth] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const [langDone, setLangDone] = useState(false);
  const [importing, setImporting] = useState(false);
  const run = async (work: () => Promise<unknown>) => {
    setBusy(true); setProblem(null); setOther('');
    try { await work(); setAdding(false); setEditing(null); setEditingBirth(null); setRemoving(null); refresh(); } catch (e) { if (isProblem(e)) setProblem(e); else setOther(errText(e)); } finally { setBusy(false); setImporting(false); }
  };
  return (
    <section className="pad settings">
      <h2>{t.settings}</h2>
      <div className="settings-card">
        <h3>{t.vaultSetting}</h3>
        <ObsidianVaultPanel status={status} lang={lang} refresh={refresh} />
      </div>
      <div className="settings-card">
        <h3>{t.languageSetting}</h3>
        <div className="row">
          {(['English', 'Hindi'] as const).map((l) => <button key={l} className={s.language === l ? 'primary' : ''} disabled={busy} aria-pressed={s.language === l} onClick={() => { if (s.language !== l) run(async () => { await api.setLanguage(l); setLangDone(true); setTimeout(() => setLangDone(false), 3000); }); }}>{l === 'English' ? 'English' : 'हिन्दी'}</button>)}
          {langDone && <span className="muted small" role="status">{t.languageSaved}</span>}
        </div>
      </div>
      <div className="settings-card">
        <h3>{t.yourCharts}</h3>
      <ul className="list">
        {s.charts.map((c) => (
          <li key={c.folder}>
            {editing?.folder === c.folder ? (
              <form className="row" onSubmit={(e) => { e.preventDefault(); if (editing.label.trim()) run(() => api.renameChart(c.folder, editing.label)); }}>
                <input value={editing.label} maxLength={60} autoFocus aria-label={t.rename} onChange={(e) => setEditing({ folder: c.folder, label: e.target.value })} onKeyDown={(e) => { if (e.key === 'Escape') setEditing(null); }} />
                <button className="primary" disabled={busy || !editing.label.trim()}>{t.save}</button>
                <button type="button" onClick={() => setEditing(null)}>{t.cancel}</button>
              </form>
            ) : (
              <div className="row between">
                <div>
                  <strong>{c.label}</strong> <span className="muted small">· {c.mode === 'free' ? t.freeBadge : t.fullBadge}</span>
                  {c.mode === 'free' && status.births?.[c.folder] && (
                    <div className="muted small chart-meta">
                      {status.births[c.folder].date} · {status.births[c.folder].time || t.birthTimeUnknown} · {status.births[c.folder].town}
                    </div>
                  )}
                </div>
                <span className="row">
                  {c.folder === s.current ? <span className="muted small">{t.current}</span> : <button disabled={busy} onClick={() => run(() => api.switchChart(c.folder))}>{t.switchTo}</button>}
                  <button className="quiet" disabled={busy} onClick={() => setEditing({ folder: c.folder, label: c.label })}>{t.rename}</button>
                  {c.mode === 'free' && status.births?.[c.folder] && <button className="quiet" disabled={busy} onClick={() => setEditingBirth(c.folder)}>{t.editBirth}</button>}
                  {s.charts.length > 1 && (removing === c.folder
                    ? <><button className="danger" disabled={busy} onClick={() => run(() => api.removeChart(c.folder))}>{t.confirmRemove}</button><button onClick={() => setRemoving(null)}>{t.cancel}</button></>
                    : <button className="quiet" disabled={busy} onClick={() => setRemoving(c.folder)}>{t.remove}</button>)}
                </span>
              </div>
            )}
            {editingBirth === c.folder && status.births?.[c.folder] && (
              <BirthForm lang={lang} busy={busy} initial={status.births[c.folder]} onCancel={() => setEditingBirth(null)} onSubmit={(b) => run(() => api.updateBirth(c.folder, b))} />
            )}
            {removing === c.folder && <p className="muted small">{t.removeNote}</p>}
          </li>
        ))}
      </ul>
      <label className="field">{t.addFile}
        <input type="file" accept=".pdf,.md,application/pdf,text/markdown" disabled={busy} onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) { setImporting(true); run(async () => { await api.importFile(await fileBase64(f), s.language, s.provider); onSync(); }); } }} />
      </label>
      {importing ? <Loader size="sm" label={t.reading} /> : <p className="muted small">{t.fileNote}</p>}
      {other && <p className="err" role="alert">{t.unexpected} {other}</p>}
      {adding ? <BirthForm lang={lang} busy={busy} onCancel={() => setAdding(false)} onSubmit={(b) => run(() => api.addPerson(b))} /> : <div className="row"><button onClick={() => setAdding(true)}>{t.addPerson}</button></div>}
      {problem && <ProblemCard problem={problem} step="your charts" lang={lang} />}
      </div>
      <div className="settings-card">
        <h3>{t.aiSetting}</h3>
        <ul className="list">
          {status.ai.map((a) => (
            <li key={a.provider}>
              <div className="row between">
                <span><strong>{PROVIDER_NAME[a.provider]}</strong>{a.version && <span className="muted"> · {a.version}</span>}</span>
                {a.ok && (s.provider === a.provider ? <span>✓</span> : <button disabled={busy} onClick={() => run(() => api.setProvider(a.provider))}>{t.useThis}</button>)}
              </div>
              {a.problem && <ProblemCard problem={a.problem} step="settings" lang={lang} provider={a.provider} onFixed={refresh} />}
            </li>
          ))}
        </ul>
        <button onClick={refresh}>{t.recheck}</button>
      </div>
      <div className="settings-card">
        <h3>{t.helpSection}</h3>
        <DiagButton lang={lang} />
        <p className="muted small">{t.privacy}</p>
        <p className="muted small">{status.vault}</p>
      </div>
    </section>
  );
}

class AppErrorBoundary extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null as string | null };
  static getDerivedStateFromError(e: unknown) { return { error: errText(e) }; }
  render() {
    if (this.state.error) return (
      <main className="setup">
        <section className="card">
          <p className="err" role="alert">{STRINGS.en.unexpected} {this.state.error}</p>
          <div className="row end"><button className="primary" onClick={() => location.reload()}>{STRINGS.en.retry}</button></div>
        </section>
      </main>
    );
    return this.props.children;
  }
}

export default function App() {
  const [status, setStatus] = useState<Status | null>(null);
  const [statusErr, setStatusErr] = useState<string | null>(null);
  const [obsidianErr, setObsidianErr] = useState<string | null>(null);
  const [vaultModal, setVaultModal] = useState(false);
  const [diyQuestion, setDiyQuestion] = useState('');
  const [view, setView] = useState<'ask' | 'saved' | 'diy' | 'settings'>('ask');
  const [changes, setChanges] = useState<Change[]>([]);
  // Collapsible sidebar (plan DS-4): remembered; starts collapsed below 1000 px.
  const [collapsed, setCollapsed] = useState<boolean>(() => {
    try { const v = localStorage.getItem('sidebar'); if (v) return v === 'collapsed'; } catch { /* storage blocked */ }
    return typeof window !== 'undefined' && window.innerWidth < 1000;
  });
  const toggle = () => { setCollapsed((c) => { try { localStorage.setItem('sidebar', c ? 'open' : 'collapsed'); } catch { /* storage blocked */ } return !c; }); };
  const refresh = useCallback(() => {
    setStatusErr(null);
    api.status().then(setStatus).catch((e) => setStatusErr(errText(e)));
  }, []);
  useEffect(refresh, [refresh]);
  const hasCharts = !!status?.settings;
  const [syncing, setSyncing] = useState(false);
  // Family charts and corrected files from the key inside the chart file (plan S1-2, S1-3), in the
  // background with a one-line status: once a day, or at once after a file is connected.
  const sync = useCallback((force: boolean) => {
    setSyncing(force);
    api.syncCharts(force).then((c) => { if (c.length) { setChanges(c); refresh(); } }).catch(() => {}).finally(() => setSyncing(false));
  }, [refresh]);
  useEffect(() => { if (hasCharts) sync(false); }, [hasCharts, sync]);
  if (statusErr) return (
    <main className="setup">
      <section className="card">
        <p className="err" role="alert">{STRINGS.en.statusLoadFailed} {statusErr}</p>
        <div className="row end"><button className="primary" onClick={refresh}>{STRINGS.en.retry}</button></div>
      </section>
    </main>
  );
  if (!status) return <main className="setup"><div className="boot"><Loader size="lg" label={STRINGS.en.appName} /></div></main>;
  if (!status.settings) return <FirstRun status={status} onDone={(s) => { refresh(); if (s) setTimeout(() => sync(true), 0); }} refresh={refresh} />;
  const lang = langOf(status.settings);
  const t = STRINGS[lang];
  // Obsidian is required (owner): until it is installed, this is the only screen.
  if (!status.obsidian_installed) return (
    <main className="setup">
      <section className="card">
        <h1>{t.obsidianRequiredTitle}</h1>
        <p className="muted">{t.obsidianRequiredNote}</p>
        {status.obsidian_problem && <ProblemCard problem={status.obsidian_problem} step="install Obsidian" lang={lang} onFixed={refresh} />}
        <div className="row end"><button onClick={refresh}>{t.recheck}</button></div>
      </section>
    </main>
  );
  return (
    <AppErrorBoundary>
    <div className={collapsed ? 'shell collapsed' : 'shell'}>
      <nav className="side" aria-label="Main">
        <button className="collapse" onClick={toggle} aria-expanded={!collapsed} aria-label={collapsed ? t.expand : t.collapse} title={collapsed ? t.expand : t.collapse}>{collapsed ? '»' : '«'}</button>
        {!collapsed && <div className="brand"><Icon name="star" /><span>{t.appName}</span></div>}
        {status.settings.charts.length > 1 ? (
          <label className="switcher">{t.chartLabel}
            <select value={status.settings.current} onChange={async (e) => { try { await api.switchChart(e.target.value); refresh(); } catch { refresh(); } }}>
              {status.settings.charts.map((c) => <option key={c.folder} value={c.folder}>{c.label} ({c.mode === 'free' ? t.freeBadge : t.fullBadge})</option>)}
            </select>
          </label>
        ) : <span className="muted small chartname">{status.settings.charts[0]?.label}</span>}
        <span className={`badge ${status.mode === 'licensed' ? 'badge--accent' : ''}`}>{status.mode === 'free' ? t.freeBadge : t.fullBadge}</span>
        {status.mode === 'free' && <ConnectFileButton lang={lang} language={status.settings.language} provider={status.settings.provider} upgradeFrom={status.settings.current} compact={collapsed} onImported={() => { refresh(); sync(true); }} className="side-connect" />}
        <button className={view === 'ask' ? 'on navbtn' : 'navbtn'} aria-label={t.ask} title={t.ask} onClick={() => setView('ask')}><Icon name="ask" /><span>{t.ask}</span></button>
        <button className={view === 'saved' ? 'on navbtn' : 'navbtn'} aria-label={t.saved} title={t.saved} onClick={() => setView('saved')}><Icon name="saved" /><span>{t.saved}</span></button>
        <button className={view === 'diy' ? 'on navbtn' : 'navbtn'} aria-label={t.diy} title={t.diy} onClick={() => setView('diy')}><Icon name="diy" /><span>{t.diy}</span></button>
        <button className="navbtn" aria-label={t.openObsidian} title={t.openObsidian} onClick={async () => { setObsidianErr(null); try { await api.openObsidian(); setTimeout(refresh, 3000); } catch (e) { setObsidianErr(isProblem(e) ? e.what : t.obsidianOpenFailed); } }}><Icon name="obsidian" /><span>{t.openObsidian}</span></button>
        <button className="navbtn" aria-label={t.diyPacks} title={t.diyPacks} onClick={() => api.open('https://astrodai.com/addons/')}><Icon name="addons" /><span>{t.diyPacks} ↗</span></button>
        <div className="grow" />
        <button className={view === 'settings' ? 'on navbtn' : 'navbtn'} aria-label={t.settings} title={t.settings} onClick={() => setView('settings')}><Icon name="settings" /><span>{t.settings}</span></button>
      </nav>
      <main className="content">
        {obsidianErr && (
          <div className="banner" role="alert">
            <span>{obsidianErr}</span>
            <button onClick={() => setObsidianErr(null)}>✓</button>
          </div>
        )}
        {status.obsidian_problem && (
          <div className="banner">
            <span>{status.obsidian_problem.code === 'obsidian_not_installed' ? t.obsidianMissing : t.obsidianNotOpened}</span>
            <div className="row">
              {status.obsidian_problem.code === 'obsidian_not_installed'
                ? <button onClick={() => api.open('https://obsidian.md/download')}>{t.installObsidian}</button>
                : <>
                    <button onClick={() => setVaultModal(true)}>{t.vaultSetupBtn}</button>
                    <button className="primary" onClick={async () => { setObsidianErr(null); try { await api.openObsidian(); setTimeout(refresh, 3000); } catch (e) { setObsidianErr(isProblem(e) ? e.what : t.obsidianOpenFailed); } }}>{t.openObsidian}</button>
                  </>}
            </div>
          </div>
        )}
        {vaultModal && <ObsidianModal status={status} lang={lang} refresh={refresh} onClose={() => setVaultModal(false)} />}
        {syncing && <div className="banner" role="status"><Loader size="sm" label={t.syncing} /></div>}
        {changes.length > 0 && (
          <div className="banner ok" role="status">
            <span>{changes.map((c) => `${c.label} ${c.kind === 'added' ? t.syncAdded : t.syncCorrected}`).join(' · ')}</span>
            <button onClick={() => setChanges([])}>✓</button>
          </div>
        )}
        {view === 'ask' && <AskView key={status.settings.current} mode={status.mode ?? 'free'} lang={lang} language={status.settings.language} refresh={refresh} onSync={() => sync(true)} provider={status.settings.provider} other={status.ai.find((a) => a.ok && a.provider !== status.settings!.provider)?.provider ?? null} birth={status.births?.[status.settings.current] ?? null} currentFolder={status.settings.current} initialQuestion={diyQuestion} onClearInitial={() => setDiyQuestion('')} />}
        {view === 'saved' && <ReadingsView key={status.settings.current} lang={lang} />}
        {view === 'diy' && <DiyView lang={lang} chartLabel={status.settings.charts.find((c) => c.folder === status.settings!.current)?.label ?? ''} mode={status.mode} language={status.settings.language} birth={status.births?.[status.settings.current] ?? null} onAsk={(q) => { setDiyQuestion(q); setView('ask'); }} />}
        {view === 'settings' && <SettingsView status={status} lang={lang} refresh={refresh} onSync={() => sync(true)} />}
      </main>
    </div>
    </AppErrorBoundary>
  );
}
