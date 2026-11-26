// Safe Markdown for answers and saved readings (plan DS-1): headings, bold, italics, code,
// lists and links become React elements. Raw HTML is never interpreted; it shows as text.
import { Fragment, type ReactNode } from 'react';

/** **bold**, *italic*, `code`, [text](https://…). Links call onLink instead of navigating. */
export function inline(text: string, onLink?: (url: string) => void): ReactNode[] {
  const out: ReactNode[] = [];
  const re = /(\*\*[^*]+\*\*|\*[^*\s][^*]*\*|`[^`]+`|\[[^\]]+\]\((https?:\/\/[^)\s]+)\))/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let i = 0;
  while ((m = re.exec(text))) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const t = m[0];
    if (t.startsWith('**')) out.push(<strong key={i++}>{t.slice(2, -2)}</strong>);
    else if (t.startsWith('`')) out.push(<code key={i++}>{t.slice(1, -1)}</code>);
    else if (t.startsWith('[')) {
      const label = t.slice(1, t.indexOf(']'));
      const url = m[2];
      out.push(<a key={i++} href={url} onClick={(e) => { e.preventDefault(); onLink?.(url); }}>{label}</a>);
    } else out.push(<em key={i++}>{t.slice(1, -1)}</em>);
    last = m.index + t.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

export function Markdown({ text, onLink }: { text: string; onLink?: (url: string) => void }) {
  const blocks: ReactNode[] = [];
  let list: string[] = [];
  let para: string[] = [];
  let k = 0;
  const flushList = () => { if (list.length) { blocks.push(<ul key={k++}>{list.map((l, i) => <li key={i}>{inline(l, onLink)}</li>)}</ul>); list = []; } };
  const flushPara = () => { if (para.length) { blocks.push(<p key={k++}>{para.map((l, i) => <Fragment key={i}>{i > 0 && <br />}{inline(l, onLink)}</Fragment>)}</p>); para = []; } };
  for (const raw of text.replace(/\r/g, '').split('\n')) {
    const line = raw.trimEnd();
    const h = /^(#{1,4})\s+(.*)$/.exec(line);
    const li = /^\s*(?:[-*]|\d+\.)\s+(.*)$/.exec(line);
    if (!line.trim()) { flushList(); flushPara(); }
    else if (h) { flushList(); flushPara(); blocks.push(h[1].length <= 2 ? <h3 key={k++}>{inline(h[2], onLink)}</h3> : <h4 key={k++}>{inline(h[2], onLink)}</h4>); }
    else if (li) { flushPara(); list.push(li[1]); }
    else { flushList(); para.push(line); }
  }
  flushList(); flushPara();
  return <div className="md">{blocks}</div>;
}
