// @vitest-environment jsdom
import { beforeAll, describe, expect, it, vi } from 'vitest';

import indexHtml from '../index.html?raw';

const { calls } = vi.hoisted(() => ({
  calls: [] as Array<{ command: string; args?: unknown }>,
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string, args?: unknown) => {
    calls.push({ command, args });
    switch (command) {
      case 'get_settings':
        return Promise.resolve({
          hotkey: 'ctrl+shift+v',
          theme: 'dark',
          onboarded: true,
          capture_enabled: true,
          ocr_enabled: true,
          retention_days: 30,
          store_titles: false,
          redact_agent: true,
          mcp_enabled: false,
          excluded_apps: [],
          poll_ms: 250,
          max_text_bytes: 100_000,
          max_image_bytes: 10_000_000,
        });
      case 'get_stats':
        return Promise.resolve({ total: 2, text: 2, image: 0, blocked: 0 });
      case 'search_query':
        return Promise.resolve({
          count: 2,
          tookMs: 1.25,
          hits: [
            {
              id: 1,
              created_at: 1_800_000_000_000,
              kind: 'text',
              text: 'first deploy timeout note',
              snippet: 'deploy timeout',
              terms: ['deploy'],
              score: 9.5,
              source_app: 'Terminal',
              char_len: 25,
              paste_count: 1,
              pinned: false,
              blocked: false,
            },
            {
              id: 2,
              created_at: 1_799_999_900_000,
              kind: 'text',
              text: 'second deploy timeout note',
              snippet: 'deploy timeout',
              terms: ['deploy'],
              score: 8.5,
              source_app: 'Notepad',
              char_len: 26,
              paste_count: 0,
              pinned: false,
              blocked: false,
            },
          ],
        });
      case 'get_image':
        return Promise.resolve('');
      case 'hide':
        return Promise.resolve(undefined);
      case 'update_settings':
        return Promise.resolve({ ok: true });
      default:
        return Promise.reject(new Error(`unexpected command: ${command}`));
    }
  },
}));

describe('overlay keyboard and ARIA flow', () => {
  beforeAll(() => {
    const body = indexHtml.match(/<body>([\s\S]*?)<\/body>/)?.[1] ?? '';
    document.body.innerHTML = body;
    HTMLElement.prototype.scrollIntoView = vi.fn();
  });

  it('uses combobox/listbox semantics and keyboard actions', async () => {
    const { initUi } = await import('./ui');
    await initUi();

    const input = document.getElementById('search-input') as HTMLInputElement;
    const results = document.getElementById('results') as HTMLDivElement;
    expect(input.getAttribute('role')).toBe('combobox');
    expect(input.getAttribute('aria-expanded')).toBe('true');
    expect(results.getAttribute('role')).toBe('listbox');

    input.value = 'deploy';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 180));

    const rows = Array.from(document.querySelectorAll<HTMLElement>('.result-row'));
    expect(rows).toHaveLength(2);
    expect(rows.every((row) => row.getAttribute('role') === 'option')).toBe(true);
    expect(input.getAttribute('aria-expanded')).toBe('true');
    expect(input.getAttribute('aria-activedescendant')).toBe(rows[0].id);
    expect(rows[0].getAttribute('aria-selected')).toBe('true');

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    const selectedRows = Array.from(document.querySelectorAll<HTMLElement>('.result-row'));
    expect(input.getAttribute('aria-activedescendant')).toBe(selectedRows[1].id);
    expect(selectedRows[1].getAttribute('aria-selected')).toBe('true');
    expect(document.getElementById('preview-app')?.textContent).toBe('Notepad');

    document.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }),
    );
    await Promise.resolve();
    expect(calls.some((call) => call.command === 'paste' && (call.args as { clipId: number }).clipId === 2)).toBe(true);

    document.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
    );
    expect(calls.some((call) => call.command === 'hide')).toBe(true);
  });
});
