// @vitest-environment jsdom
import { beforeAll, describe, expect, it, vi } from 'vitest';

import indexHtml from '../index.html?raw';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string) => {
    switch (command) {
      case 'get_settings':
        return Promise.resolve({
          hotkey: 'ctrl+shift+v',
          theme: 'dark',
          onboarded: false,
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
        return Promise.resolve({
          ok: true,
          warning: 'Hotkey saved, but it could not be registered.',
        });
      default:
        return Promise.reject(new Error(`unexpected command: ${command}`));
    }
  },
}));

describe('onboarding warning feedback', () => {
  beforeAll(() => {
    const body = indexHtml.match(/<body>([\s\S]*?)<\/body>/)?.[1] ?? '';
    document.body.innerHTML = body;
  });

  it('finishes onboarding with a warning when the hotkey cannot be registered', async () => {
    const { initUi } = await import('./ui');
    await initUi();
    await new Promise((resolve) => setTimeout(resolve, 0));

    const finish = document.getElementById('onboard-finish') as HTMLButtonElement;
    finish.click();
    await new Promise((resolve) => setTimeout(resolve, 0));

    const warning = document.querySelector<HTMLElement>('.toast.is-warning');
    expect(warning?.textContent).toBe('Hotkey saved, but it could not be registered.');
    expect(document.getElementById('onboarding')?.getAttribute('aria-hidden')).toBe('true');
    expect(document.querySelector('.toast.is-success')).toBeNull();
  });
});
