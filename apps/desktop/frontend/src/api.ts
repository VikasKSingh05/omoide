import { invoke } from '@tauri-apps/api/core';

import type { Ack, SearchResponse, Settings, SettingsPatch, Stats } from './types';

export const api = {
  search(query: string): Promise<SearchResponse> {
    return invoke('search_query', { query });
  },
  paste(clipId: number): Promise<Ack> {
    return invoke('paste', { clipId });
  },
  copyOnly(clipId: number): Promise<Ack> {
    return invoke('copy_only', { clipId });
  },
  pin(clipId: number, pinned: boolean): Promise<Ack> {
    return invoke('pin', { clipId, pinned });
  },
  remove(clipId: number): Promise<Ack> {
    return invoke('delete', { clipId });
  },
  getSettings(): Promise<Settings> {
    return invoke('get_settings');
  },
  updateSettings(patch: SettingsPatch): Promise<Ack> {
    return invoke('update_settings', { patch });
  },
  getStats(): Promise<Stats> {
    return invoke('get_stats');
  },
  getImage(digest: string): Promise<string> {
    return invoke('get_image', { digest });
  },
  hide(): Promise<void> {
    return invoke('hide');
  },
};

export function isAck(value: unknown): value is Ack {
  return typeof value === 'object' && value !== null && 'ok' in value;
}
