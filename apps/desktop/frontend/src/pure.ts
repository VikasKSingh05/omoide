export function flatten(value: unknown): string {
  return String(value ?? '')
    .replace(/\s+/g, ' ')
    .trim();
}

export function truncate(value: string, max: number): string {
  return value.length > max ? `${value.slice(0, max)}…` : value;
}

export function kindLabel(kind: string): string {
  if (kind === 'image') return 'IMG';
  if (kind === 'html') return 'HTML';
  return 'TXT';
}

export function relativeTime(timestamp: number, now = Date.now()): string {
  const value = Number(timestamp);
  if (!Number.isFinite(value) || value <= 0) return 'unknown time';
  const seconds = Math.max(0, Math.floor((now - value) / 1000));
  if (seconds < 5) return 'just now';
  if (seconds < 60) return `${seconds} sec ago`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} hr${hours === 1 ? '' : 's'} ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days} day${days === 1 ? '' : 's'} ago`;
  const weeks = Math.floor(days / 7);
  if (weeks < 5) return `${weeks} week${weeks === 1 ? '' : 's'} ago`;
  const months = Math.floor(days / 30);
  if (months < 12) return `${months} month${months === 1 ? '' : 's'} ago`;
  const years = Math.floor(days / 365);
  return `${years} year${years === 1 ? '' : 's'} ago`;
}

export interface TextRange {
  start: number;
  end: number;
}

export function highlightRanges(value: string, terms: readonly string[]): TextRange[] {
  const source = String(value ?? '');
  const lower = source.toLowerCase();
  const ranges: TextRange[] = [];
  const seen = new Set<string>();

  for (const raw of terms.slice(0, 32)) {
    if (typeof raw !== 'string') continue;
    const needle = raw.trim().toLowerCase();
    if (!needle || seen.has(needle)) continue;
    seen.add(needle);
    let from = 0;
    while (from < lower.length) {
      const start = lower.indexOf(needle, from);
      if (start === -1) break;
      ranges.push({ start, end: start + needle.length });
      from = start + Math.max(1, needle.length);
    }
  }

  ranges.sort((a, b) => a.start - b.start || a.end - b.end);
  const merged: TextRange[] = [];
  for (const range of ranges) {
    const last = merged[merged.length - 1];
    if (last && range.start <= last.end) {
      last.end = Math.max(last.end, range.end);
    } else {
      merged.push({ ...range });
    }
  }
  return merged;
}

export function appendHighlighted(container: HTMLElement, value: string, terms: readonly string[]): void {
  const source = String(value ?? '');
  const ranges = highlightRanges(source, terms);
  let cursor = 0;
  for (const range of ranges) {
    if (range.start > cursor) container.append(document.createTextNode(source.slice(cursor, range.start)));
    const mark = document.createElement('mark');
    mark.textContent = source.slice(range.start, range.end);
    container.append(mark);
    cursor = range.end;
  }
  if (cursor < source.length) container.append(document.createTextNode(source.slice(cursor)));
}

export function excludedFromText(value: string): string[] {
  return value
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

export function countLabel(count: number): string {
  return `${count} result${count === 1 ? '' : 's'}`;
}
