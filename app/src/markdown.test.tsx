import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { Markdown } from './markdown';

const html = (t: string) => renderToStaticMarkup(<Markdown text={t} />);

describe('safe markdown (plan DS-1)', () => {
  it('formats the block style the file asks the AI to use', () => {
    const out = html('## In short\nYou are in a **Venus** period.\n\n- Timing: *until 2027*\n- Then `Mercury`');
    expect(out).toBe('<div class="md"><h3>In short</h3><p>You are in a <strong>Venus</strong> period.</p><ul><li>Timing: <em>until 2027</em></li><li>Then <code>Mercury</code></li></ul></div>');
  });
  it('never runs HTML from an answer', () => {
    const out = html('<script>alert(1)</script> and <img src=x onerror=alert(1)>');
    expect(out).not.toContain('<script>');
    expect(out).not.toContain('<img');
    expect(out).toContain('&lt;script&gt;');
  });
  it('only makes http(s) links, and keeps other brackets as text', () => {
    expect(html('[site](https://astrodai.com)')).toContain('<a href="https://astrodai.com">site</a>');
    expect(html('[bad](javascript:alert(1))')).not.toContain('<a');
  });
  it('keeps single line breaks inside a paragraph', () => {
    expect(html('line one\nline two')).toBe('<div class="md"><p>line one<br/>line two</p></div>');
  });
});
