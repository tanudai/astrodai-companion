import { describe, expect, it } from 'vitest';
import { LIBRARY, STRINGS } from './strings';

describe('strings (plan DR7)', () => {
  it('every screen word exists in English and Hindi, and none is empty', () => {
    const keys = Object.keys(STRINGS.en).sort();
    expect(Object.keys(STRINGS.hi).sort()).toEqual(keys);
    for (const lang of ['en', 'hi'] as const) for (const k of keys) expect((STRINGS[lang] as Record<string, string>)[k].trim(), `${lang}.${k}`).not.toBe('');
  });
  it('the question library has the same areas and counts in both languages, with no personal examples', () => {
    expect(LIBRARY.hi.map((g) => g.questions.length)).toEqual(LIBRARY.en.map((g) => g.questions.length));
    const all = LIBRARY.en.flatMap((g) => g.questions).join(' ');
    expect(all).not.toMatch(/\b(19|20)\d\d\b|Delhi|Mumbai|John/);
    expect(LIBRARY.en.length).toBeGreaterThanOrEqual(10);
  });
  it('uses no dashes in sentences', () => {
    for (const lang of ['en', 'hi'] as const) for (const v of Object.values(STRINGS[lang])) expect(v).not.toMatch(/[–—]/);
  });
});
