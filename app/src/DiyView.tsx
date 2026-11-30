import { Component, type ReactNode, useEffect, useRef, useState } from 'react';
import { api, isProblem, type Birth, type DiyWidget, type Mode } from './api';
import { convertFileSrc } from '@tauri-apps/api/core';
import { STRINGS, type Lang } from './strings';

class DiyErrorBoundary extends Component<{ fallback: string; children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() { return { failed: true }; }
  render() {
    if (this.state.failed) return <p className="err" role="alert">{this.props.fallback}</p>;
    return this.props.children;
  }
}

const IDEA_CHIPS: Record<Lang, string[]> = {
  en: ['Notion export & sync card', 'Personal goal & dasha dashboard maker', 'Decision checklist with AI prompt', 'Weekly habit & remedy tracker'],
  hi: ['Notion एक्सपोर्ट और सिंक कार्ड', 'व्यक्तिगत लक्ष्य और दशा डैशबोर्ड मेकर', 'AI प्रॉम्प्ट के साथ निर्णय चेकलिस्ट', 'साप्ताहिक उपाय और आदत ट्रैकर'],
};

function buildPrompt(idea: string): string {
  const goal = idea.trim() || 'a daily moon phase and reflection card';
  return `Create a self-contained single-file HTML widget (HTML + <style> + <script>) for Astrodai Companion.
Rules:
- Everything must be in one HTML file with no external network requests or CDN imports.
- Return ONLY the complete HTML code inside a single \`\`\`html code block so I can copy and paste it.
- Match the Astrodai palette: background #f7f8f2, text #183d35, muted #4f5d56, accent #426b3d, gold #c5d99a, border #d9ded0.
- Use font-family: 'DM Sans', system-ui, sans-serif.
- Read-only context is available on window.ASTRODAI (also listen for 'astrodai:ready' event):
  { chartLabel: string, mode: "free" | "licensed", language: string, birth: { name, date, time, town } | null }
- Safe host actions are on window.ASTRODAI_API:
  { copy(text), saveState(obj), ask(question) } and saved state on window.ASTRODAI_STATE.
- Keep it responsive and compact (around 240px to 360px tall).

Build me: ${goal}`;
}

function injectContext(html: string, file: string, ctx: { chartLabel: string; mode: Mode | null; language: string; birth: Birth | null }, state: unknown): string {
  const safeCtx = JSON.stringify(ctx).replace(/</g, '\\u003c');
  const safeState = JSON.stringify(state ?? null).replace(/</g, '\\u003c');
  const safeFile = JSON.stringify(file).replace(/</g, '\\u003c');
  const head = `<script>
window.ASTRODAI = ${safeCtx};
window.ASTRODAI_STATE = ${safeState};
window.ASTRODAI_API = {
  copy: function(t){ parent.postMessage({ type: 'astrodai:clipboard', text: String(t || '') }, '*'); return Promise.resolve(); },
  saveState: function(v){ parent.postMessage({ type: 'astrodai:storage:set', file: ${safeFile}, value: v }, '*'); },
  ask: function(q){ parent.postMessage({ type: 'astrodai:ask', question: String(q || '') }, '*'); }
};
window.addEventListener('error', function(e){ parent.postMessage({ type: 'astrodai:error', file: ${safeFile}, message: e.message || 'Widget error' }, '*'); });
window.addEventListener('load', function(){ parent.postMessage({ type: 'astrodai:resize', file: ${safeFile}, height: document.documentElement.scrollHeight }, '*'); });
</script>`;
  if (/<head[^>]*>/i.test(html)) return html.replace(/<head[^>]*>/i, (m) => `${m}\n${head}`);
  if (/<html[^>]*>/i.test(html)) return html.replace(/<html[^>]*>/i, (m) => `${m}\n<head><meta charset="utf-8">${head}</head>`);
  return `<!doctype html><html><head><meta charset="utf-8">${head}</head><body>${html}</body></html>`;
}

const IN_TAURI = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export function DiyView({ lang, chartLabel, mode, language, birth, onAsk }: { lang: Lang; chartLabel: string; mode: Mode | null; language: string; birth: Birth | null; onAsk?: (q: string) => void }) {
  const t = STRINGS[lang];
  const [widgets, setWidgets] = useState<DiyWidget[]>([]);
  const [name, setName] = useState('');
  const [html, setHtml] = useState('');
  const [idea, setIdea] = useState('');
  const [adding, setAdding] = useState(false);
  const [copied, setCopied] = useState(false);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  const [widgetErrors, setWidgetErrors] = useState<Record<string, string>>({});
  const [heights, setHeights] = useState<Record<string, number>>({});
  const frames = useRef<Record<string, HTMLIFrameElement | null>>({});

  useEffect(() => {
    api.diyList().then(setWidgets).catch((e) => setErr(isProblem(e) ? e.what : String(e)));
  }, []);

  const ctx = { chartLabel, mode, language, birth };

  useEffect(() => {
    const onMsg = (e: MessageEvent) => {
      const d = e.data;
      if (!d || typeof d !== 'object') return;
      if (d.type === 'astrodai:clipboard' && typeof d.text === 'string') {
        navigator.clipboard.writeText(d.text).catch(() => {});
      } else if (d.type === 'astrodai:storage:set' && typeof d.file === 'string') {
        try { localStorage.setItem(`diy:${d.file}`, JSON.stringify(d.value)); } catch { /* storage blocked */ }
      } else if (d.type === 'astrodai:ask' && typeof d.question === 'string' && d.question.trim()) {
        onAsk?.(d.question.trim());
      } else if (d.type === 'astrodai:resize' && typeof d.file === 'string' && typeof d.height === 'number') {
        setHeights((prev) => ({ ...prev, [d.file]: Math.max(200, Math.min(640, d.height + 8)) }));
      } else if (d.type === 'astrodai:error' && typeof d.file === 'string') {
        setWidgetErrors((prev) => ({ ...prev, [d.file]: String(d.message || t.diyError) }));
      }
    };
    window.addEventListener('message', onMsg);
    return () => window.removeEventListener('message', onMsg);
  }, [onAsk, t.diyError]);

  const savedState = (file: string) => {
    try { const raw = localStorage.getItem(`diy:${file}`); return raw ? JSON.parse(raw) : null; }
    catch { return null; }
  };

  const promptText = buildPrompt(idea);
  const copyPrompt = async () => {
    try { await navigator.clipboard.writeText(promptText); setCopied(true); setTimeout(() => setCopied(false), 2500); }
    catch { /* clipboard blocked */ }
  };
  const openAssistant = (which: 'claude' | 'chatgpt') => {
    const q = encodeURIComponent(promptText);
    api.open(which === 'claude' ? `https://claude.ai/new?q=${q}` : `https://chatgpt.com/?q=${q}`);
  };

  const openFolder = async () => {
    try { const dir = await api.diyFolder(); await api.reveal(dir); }
    catch (e) { setErr(isProblem(e) ? e.what : String(e)); }
  };

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!html.trim() || busy) return;
    setBusy(true); setErr('');
    try {
      setWidgets(await api.diySave(name || 'widget', html));
      setName(''); setHtml(''); setAdding(false);
    } catch (ex) {
      setErr(isProblem(ex) ? ex.what : String(ex));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (file: string) => {
    setBusy(true); setErr('');
    try { setWidgets(await api.diyRemove(file)); setConfirmRemove(null); }
    catch (ex) { setErr(isProblem(ex) ? ex.what : String(ex)); }
    finally { setBusy(false); }
  };

  return (
    <DiyErrorBoundary fallback={t.diyError}>
      <section className="pad diy">
        <div className="row between">
          <div>
            <h2>{t.diyTitle}</h2>
            <p className="muted">{t.diyNote}</p>
          </div>
        </div>
        <div className="diy-builder">
          <h3>{t.diyBuildTitle}</h3>
          <p className="muted small">{t.diyBuildNote}</p>
          <label className="field">{t.diyIdeaLabel}
            <input value={idea} onChange={(e) => setIdea(e.target.value)} placeholder={t.diyIdeaHint} />
          </label>
          <div className="chips">
            {IDEA_CHIPS[lang].map((chip) => (
              <button key={chip} type="button" className="chip" onClick={() => setIdea(chip)}>{chip}</button>
            ))}
          </div>
          <div className="row">
            <button type="button" className="primary" onClick={() => openAssistant('claude')}>{t.askClaude} ↗</button>
            <button type="button" className="primary" onClick={() => openAssistant('chatgpt')}>{t.askChatGPT} ↗</button>
            <button type="button" onClick={copyPrompt}>{copied ? `✓ ${t.diyPromptCopied}` : t.diyCopyPrompt}</button>
          </div>
        </div>
        <div className="row">
          <button className="primary" onClick={() => setAdding((v) => !v)}>{adding ? t.cancel : t.diyAddTitle}</button>
          <button className="quiet" onClick={openFolder}>{t.diyOpenFolder}</button>
          <button className="quiet" onClick={() => api.open('https://astrodai.com/addons/')}>{t.addons} ↗</button>
        </div>
        {err && <p className="err" role="alert">{err}</p>}
        {adding && (
          <form className="diy-form" onSubmit={save}>
            <label className="field">{t.diyNameLabel}
              <input value={name} maxLength={50} onChange={(e) => setName(e.target.value)} placeholder={t.diyNameHint} />
            </label>
            <label className="field">{t.diyHtmlLabel}
              <textarea rows={8} value={html} onChange={(e) => setHtml(e.target.value)} placeholder="<!doctype html>..." />
            </label>
            <div className="row end">
              <button type="button" onClick={() => setAdding(false)}>{t.cancel}</button>
              <button className="primary" disabled={busy || !html.trim()}>{t.diySave}</button>
            </div>
          </form>
        )}
        {widgets.length === 0 ? (
          <p className="note muted">{t.diyEmpty}</p>
        ) : (
          <div className="diy-grid">
            {widgets.map((w) => (
              <DiyErrorBoundary key={w.file} fallback={t.diyError}>
                <article className="diy-card">
                  <div className="row between">
                    <strong>{w.title}</strong>
                    <div className="row">
                      {confirmRemove === w.file ? (
                        <>
                          <button className="danger small" disabled={busy} onClick={() => remove(w.file)}>{t.remove}</button>
                          <button className="quiet small" onClick={() => setConfirmRemove(null)}>{t.cancel}</button>
                        </>
                      ) : (
                        <button className="quiet small" disabled={busy} onClick={() => setConfirmRemove(w.file)}>{t.remove}</button>
                      )}
                    </div>
                  </div>
                  {widgetErrors[w.file] && <p className="err small" role="alert">{widgetErrors[w.file]}</p>}
                  <iframe
                    ref={(el) => { frames.current[w.file] = el; }}
                    className="diy-frame"
                    style={heights[w.file] ? { height: `${heights[w.file]}px` } : undefined}
                    sandbox="allow-scripts"
                    title={w.title}
                    src={IN_TAURI ? convertFileSrc(w.file, 'astrodai-widget') : undefined}
                    srcDoc={!IN_TAURI ? injectContext(w.html, w.file, ctx, savedState(w.file)) : undefined}
                    onLoad={() => {
                      if (IN_TAURI) {
                        frames.current[w.file]?.contentWindow?.postMessage({ type: 'astrodai:init', ctx, state: savedState(w.file) }, '*');
                      }
                    }}
                  />
                </article>
              </DiyErrorBoundary>
            ))}
          </div>
        )}
      </section>
    </DiyErrorBoundary>
  );
}
