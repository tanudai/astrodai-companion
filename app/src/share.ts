// Share card for a saved reading (plan E4): question, answer, astrodai.com. No birth details,
// no chart data. Drawn on a canvas in the brand colours; 1080×1350 (fits WhatsApp and Instagram).

/** Plain text from the answer's Markdown, keeping line breaks between blocks. */
export function plain(md: string): string {
  return md
    .replace(/^---[\s\S]*?\n---\n/, '')
    .replace(/^#{1,4}\s+/gm, '')
    .replace(/\*\*([^*]+)\*\*/g, '$1')
    .replace(/\*([^*]+)\*/g, '$1')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/^[ \t]*[-*][ \t]+/gm, '• ')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

function wrap(ctx: CanvasRenderingContext2D, text: string, width: number): string[] {
  const lines: string[] = [];
  for (const para of text.split('\n')) {
    if (!para.trim()) { lines.push(''); continue; }
    let line = '';
    for (const word of para.split(/\s+/)) {
      const next = line ? `${line} ${word}` : word;
      if (ctx.measureText(next).width > width && line) { lines.push(line); line = word; } else line = next;
    }
    lines.push(line);
  }
  return lines;
}

export async function card(question: string, answer: string): Promise<string> {
  await document.fonts.ready;
  const W = 1080, H = 1350, pad = 88;
  const c = document.createElement('canvas'); c.width = W; c.height = H;
  const ctx = c.getContext('2d')!;
  ctx.fillStyle = '#183d35'; ctx.fillRect(0, 0, W, H);
  ctx.fillStyle = '#f7f8f2'; ctx.font = '400 52px "DM Serif Display", Georgia, serif';
  let y = pad + 40;
  for (const l of wrap(ctx, question, W - pad * 2).slice(0, 4)) { ctx.fillText(l, pad, y); y += 64; }
  y += 24;
  ctx.fillStyle = '#dceab5'; ctx.fillRect(pad, y, 120, 4); y += 56;
  ctx.fillStyle = '#e6ede4'; ctx.font = '400 34px "DM Sans", system-ui, sans-serif';
  const max = Math.floor((H - y - 160) / 48);
  const lines = wrap(ctx, plain(answer), W - pad * 2);
  for (const l of lines.slice(0, max)) { ctx.fillText(l, pad, y); y += 48; }
  if (lines.length > max) { ctx.fillText('…', pad, y); }
  ctx.fillStyle = '#dceab5'; ctx.font = '600 30px "DM Sans", system-ui, sans-serif';
  ctx.fillText('astrodai.com', pad, H - pad);
  return c.toDataURL('image/png').split(',')[1];
}
