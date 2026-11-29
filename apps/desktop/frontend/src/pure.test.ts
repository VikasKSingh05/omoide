// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';

import {
  appendHighlighted,
  countLabel,
  excludedFromText,
  flatten,
  highlightRanges,
  kindLabel,
  relativeTime,
  truncate,
} from './pure';

describe('pure display helpers', () => {
  it('flattens clip text without parsing markup', () => {
    expect(flatten('  hello\t\nworld  ')).toBe('hello world');
    expect(flatten(undefined)).toBe('');
  });

  it('truncates long values', () => {
    expect(truncate('abcdef', 3)).toBe('abc…');
    expect(truncate('abc', 3)).toBe('abc');
  });

  it('labels clip kinds', () => {
    expect(kindLabel('image')).toBe('IMG');
    expect(kindLabel('html')).toBe('HTML');
    expect(kindLabel('text')).toBe('TXT');
  });

  it('formats relative times', () => {
    const now = 1_800_000_000_000;
    expect(relativeTime(now - 1_000, now)).toBe('just now');
    expect(relativeTime(now - 90_000, now)).toBe('1 min ago');
    expect(relativeTime(now - 3_600_000 * 3, now)).toBe('3 hrs ago');
    expect(relativeTime(0, now)).toBe('unknown time');
  });

  it('merges overlapping highlight ranges case-insensitively', () => {
    expect(highlightRanges('Deploy timeout and deploy again', ['DEPLOY', 'time'])).toEqual([
      { start: 0, end: 6 },
      { start: 7, end: 11 },
      { start: 19, end: 25 },
    ]);
  });

  it('appends highlights as text nodes and mark elements only', () => {
    const container = document.createElement('div');
    appendHighlighted(container, 'alpha beta alpha', ['alpha']);
    expect(container.textContent).toBe('alpha beta alpha');
    expect(container.querySelectorAll('mark')).toHaveLength(2);
    expect(container.querySelector('mark')?.textContent).toBe('alpha');
  });

  it('parses excluded apps and result counts', () => {
    expect(excludedFromText('Notepad\n  Chrome \r\n\n')).toEqual(['Notepad', 'Chrome']);
    expect(countLabel(1)).toBe('1 result');
    expect(countLabel(2)).toBe('2 results');
  });
});
