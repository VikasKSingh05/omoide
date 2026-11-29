// @vitest-environment jsdom
import { beforeAll, describe, expect, it, vi } from 'vitest';

import indexHtml from '../index.html?raw';

const { updateSettings } = vi.hoisted(() => ({
  updateSettings: vi.fn(),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string, args?: unknown) => {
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
        return Promise.resolve({ total: 0, text: 0, image: 0, blocked: 0 });
      case 'update_settings':
        updateSettings(args);
        return Promise.resolve({
          ok: true,
          warning: 'Hotkey saved, but it could not be registered.',
        });
      default:
        return Promise.reject(new Error(`unexpected command: ${command}`));
    }
  },
}));

describe('settings warning feedback', () => {
  beforeAll(() => {
    const body = indexHtml.match(/<body>([\s\S]*?)<\/body>/)?.[1] ?? '';
    document.body.innerHTML = body;
  });

  it('shows the backend warning instead of a success toast', async () => {
    const { initUi } = await import('./ui');
    await initUi();
    await new Promise((resolve) => setTimeout(resolve, 0));

    const form = document.getElementById('settings-form') as HTMLFormElement;
    form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await new Promise((resolve) => setTimeout(resolve, 0));

    const warning = document.querySelector<HTMLElement>('.toast.is-warning');
    expect(updateSettings).toHaveBeenCalled();
    expect(warning?.textContent).toBe('Hotkey saved, but it could not be registered.');
    expect(document.querySelector('.toast.is-success')).toBeNull();
  });
});
