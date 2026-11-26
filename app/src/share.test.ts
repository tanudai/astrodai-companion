import { describe, expect, it } from 'vitest';
import { plain } from './share';

describe('share card text (plan E4)', () => {
  it('turns the saved reading into plain text without the header block', () => {
    const md = '---\nquestion: "x"\nasked: 2026-11-26\n---\n\n## In short\nYou are in a **Venus** period.\n\n- Next: *Mercury*';
    expect(plain(md)).toBe('In short\nYou are in a Venus period.\n\n• Next: Mercury');
  });
  it('never carries the saved reading header (dates, AI, file version) onto the card', () => {
    expect(plain('---\nasked: 2026-11-26 10:00\nai: claude\nfile_version: v2\n---\nHello')).toBe('Hello');
  });
});
