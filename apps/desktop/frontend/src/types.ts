export interface Clip {
  id: number;
  created_at: number;
  kind: 'text' | 'html' | 'image' | string;
  text: string;
  html?: string;
  blob_hash?: string;
  source_app: string;
  source_title?: string;
  char_len: number;
  paste_count: number;
  last_pasted_at?: number | null;
  pinned: boolean;
  blocked: boolean;
}

export interface SearchHit extends Clip {
  score: number;
  terms: string[];
  snippet: string;
}

export interface SearchResponse {
  hits: SearchHit[];
  count: number;
  tookMs: number;
}

export interface Settings {
  hotkey: string;
  theme: 'dark' | 'light' | string;
  onboarded: boolean;
  capture_enabled: boolean;
  ocr_enabled: boolean;
  retention_days: number;
  store_titles: boolean;
  redact_agent: boolean;
  mcp_enabled: boolean;
  excluded_apps: string[];
  poll_ms: number;
  max_text_bytes: number;
  max_image_bytes: number;
}

export interface SettingsPatch {
  hotkey?: string;
  theme?: string;
  onboarded?: boolean;
  capture_enabled?: boolean;
  ocr_enabled?: boolean;
  retention_days?: number;
  store_titles?: boolean;
  redact_agent?: boolean;
  mcp_enabled?: boolean;
  excluded_apps?: string[];
}

export interface Stats {
  total: number;
  text: number;
  image: number;
  blocked: number;
  oldest_day?: string | null;
}

export interface Ack {
  ok: boolean;
  error?: string;
  warning?: string;
}
