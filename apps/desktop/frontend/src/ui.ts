import { api, isAck } from './api';
import { appendHighlighted, countLabel, excludedFromText, flatten, kindLabel, relativeTime, truncate } from './pure';
import type { Ack, SearchHit, SearchResponse, Settings, SettingsPatch } from './types';

declare global {
  interface Window {
    omoideFocus?: () => void;
  }
}

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`missing element #${id}`);
  return node as T;
}

interface Ui {
  search: HTMLInputElement;
  results: HTMLDivElement;
  resultCount: HTMLSpanElement;
  footerCount: HTMLSpanElement;
  footerTiming: HTMLSpanElement;
  previewKind: HTMLSpanElement;
  previewApp: HTMLSpanElement;
  previewTime: HTMLSpanElement;
  previewBody: HTMLDivElement;
  previewMeta: HTMLDivElement;
  themeToggle: HTMLButtonElement;
  settingsToggle: HTMLButtonElement;
  drawer: HTMLElement;
  settingsClose: HTMLButtonElement;
  settingsForm: HTMLFormElement;
  hotkey: HTMLInputElement;
  capture: HTMLInputElement;
  ocr: HTMLInputElement;
  storeTitles: HTMLInputElement;
  redactAgent: HTMLInputElement;
  mcp: HTMLInputElement;
  retention: HTMLInputElement;
  excluded: HTMLTextAreaElement;
  statsLine: HTMLDivElement;
  toasts: HTMLDivElement;
  onboarding: HTMLDivElement;
  onboardStepLabel: HTMLParagraphElement;
  onboardCapture: HTMLInputElement;
  onboardOcr: HTMLInputElement;
  onboardHotkey: HTMLInputElement;
  onboardBack: HTMLButtonElement;
  onboardNext: HTMLButtonElement;
  onboardFinish: HTMLButtonElement;
}

const ui: Ui = {
  search: byId<HTMLInputElement>('search-input'),
  results: byId<HTMLDivElement>('results'),
  resultCount: byId<HTMLSpanElement>('result-count'),
  footerCount: byId<HTMLSpanElement>('footer-count'),
  footerTiming: byId<HTMLSpanElement>('footer-timing'),
  previewKind: byId<HTMLSpanElement>('preview-kind'),
  previewApp: byId<HTMLSpanElement>('preview-app'),
  previewTime: byId<HTMLSpanElement>('preview-time'),
  previewBody: byId<HTMLDivElement>('preview-body'),
  previewMeta: byId<HTMLDivElement>('preview-meta'),
  themeToggle: byId<HTMLButtonElement>('theme-toggle'),
  settingsToggle: byId<HTMLButtonElement>('settings-toggle'),
  drawer: byId<HTMLElement>('settings-drawer'),
  settingsClose: byId<HTMLButtonElement>('settings-close'),
  settingsForm: byId<HTMLFormElement>('settings-form'),
  hotkey: byId<HTMLInputElement>('set-hotkey'),
  capture: byId<HTMLInputElement>('set-capture'),
  ocr: byId<HTMLInputElement>('set-ocr'),
  storeTitles: byId<HTMLInputElement>('set-store-titles'),
  redactAgent: byId<HTMLInputElement>('set-redact-agent'),
  mcp: byId<HTMLInputElement>('set-mcp'),
  retention: byId<HTMLInputElement>('set-retention'),
  excluded: byId<HTMLTextAreaElement>('set-excluded'),
  statsLine: byId<HTMLDivElement>('stats-line'),
  toasts: byId<HTMLDivElement>('toasts'),
  onboarding: byId<HTMLDivElement>('onboarding'),
  onboardStepLabel: byId<HTMLParagraphElement>('onboarding-step-label'),
  onboardCapture: byId<HTMLInputElement>('onboard-capture'),
  onboardOcr: byId<HTMLInputElement>('onboard-ocr'),
  onboardHotkey: byId<HTMLInputElement>('onboard-hotkey'),
  onboardBack: byId<HTMLButtonElement>('onboard-back'),
  onboardNext: byId<HTMLButtonElement>('onboard-next'),
  onboardFinish: byId<HTMLButtonElement>('onboard-finish'),
};

interface State {
  hits: SearchHit[];
  selected: number;
  query: string;
  searchId: number;
  previewId: number;
  settings: Settings | null;
  settingsOpen: boolean;
  onboardStep: number;
  started: boolean;
}

const state: State = {
  hits: [],
  selected: -1,
  query: '',
  searchId: 0,
  previewId: 0,
  settings: null,
  settingsOpen: false,
  onboardStep: 0,
  started: false,
};

let debounceTimer: number | undefined;

function showToast(message: string, kind: 'info' | 'warning' | 'error' | 'success' = 'info'): void {
  const toast = document.createElement('div');
  const variant =
    kind === 'error' ? ' is-error' : kind === 'success' ? ' is-success' : kind === 'warning' ? ' is-warning' : '';
  toast.className = `toast${variant}`;
  toast.textContent = String(message);
  ui.toasts.append(toast);
  while (ui.toasts.children.length > 3) ui.toasts.firstElementChild?.remove();
  window.setTimeout(() => toast.remove(), kind === 'error' || kind === 'warning' ? 4200 : 2800);
}

async function call<T>(action: () => Promise<T>, label: string, silent = false): Promise<T | null> {
  try {
    return await action();
  } catch (error) {
    if (!silent) {
      const detail = error instanceof Error ? error.message : String(error);
      showToast(`Failed to ${label}: ${detail}`, 'error');
    }
    return null;
  }
}

function element(tag: string, className?: string, text?: string): HTMLElement {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = String(text);
  return node;
}

function stateView(title: string, sub: string): HTMLElement {
  const view = element('div', 'state-view');
  const icon = element('div', 'state-icon');
  icon.innerHTML =
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4.5 5.5h15v11h-8.2L7.8 20v-3.5H4.5z"></path><path d="M8.5 10.2h7"></path></svg>';
  view.append(icon, element('div', 'state-title', title), element('div', 'state-sub', sub));
  return view;
}

function kindBadge(kind: string): HTMLElement {
  const badge = element('span', 'kind-badge', kindLabel(kind));
  if (kind === 'image') badge.classList.add('kind-image');
  return badge;
}

function renderEmptyState(): void {
  ui.results.replaceChildren();
  const view = stateView(
    'Search your clipboard',
    'Type a word, snippet, URL, or error text. Text inside screenshots is searchable too.',
  );
  const keys = element('div', 'state-keys');
  keys.append(
    element('kbd', undefined, '↑'),
    element('kbd', undefined, '↓'),
    document.createTextNode(' navigate'),
    element('span', 'dot-separator', '·'),
    element('kbd', undefined, '↵'),
    document.createTextNode(' paste'),
  );
  view.append(keys);
  ui.results.append(view);
}

function renderMessage(title: string, sub: string): void {
  ui.results.replaceChildren(stateView(title, sub));
}

function buildRow(hit: SearchHit, index: number): HTMLElement {
  const row = element('div', 'result-row');
  row.dataset.id = String(hit.id);
  row.id = `clip-${hit.id}`;
  row.setAttribute('role', 'option');
  row.setAttribute('aria-selected', index === state.selected ? 'true' : 'false');
  if (index === state.selected) row.classList.add('is-selected');

  const top = element('div', 'row-top');
  top.append(kindBadge(hit.kind));
  top.append(element('span', 'row-source', hit.source_app || 'unknown app'));
  top.append(element('span', 'row-spacer'));
  if (hit.pinned) top.append(element('span', 'row-pin', 'PIN'));
  if (hit.blocked) top.append(element('span', 'row-blocked', 'BLOCKED'));
  const pastes = Number(hit.paste_count) || 0;
  if (pastes > 0) top.append(element('span', 'row-count', `×${pastes}`));
  top.append(element('span', 'row-time', relativeTime(hit.created_at)));

  const line = element('div', 'row-text');
  const full = flatten(hit.text);
  if (!full) {
    line.classList.add('is-empty');
    line.textContent = hit.kind === 'image' ? 'Screenshot (no recognized text)' : 'Empty clip';
  } else {
    appendHighlighted(line, truncate(full, 180), hit.terms);
  }
  row.append(top, line);
  row.title = truncate(full || `${kindLabel(hit.kind)} clip`, 300);
  return row;
}

function renderResults(): void {
  ui.results.replaceChildren();
  ui.search.setAttribute('aria-expanded', String(state.hits.length > 0));
  if (!state.hits.length) {
    ui.search.setAttribute('aria-activedescendant', '');
    renderEmptyState();
    return;
  }
  const fragment = document.createDocumentFragment();
  state.hits.forEach((hit, index) => fragment.append(buildRow(hit, index)));
  ui.results.append(fragment);
  const selected = ui.results.querySelector<HTMLElement>('.result-row.is-selected');
  ui.search.setAttribute('aria-activedescendant', selected?.id ?? '');
}

function currentHit(): SearchHit | null {
  return state.hits[state.selected] ?? null;
}

function selectIndex(index: number, scroll = false): void {
  if (!state.hits.length) return;
  state.selected = (index + state.hits.length) % state.hits.length;
  renderResults();
  void renderPreview();
  if (scroll) {
    ui.results.querySelector('.result-row.is-selected')?.scrollIntoView({ block: 'nearest' });
  }
}

function renderPreviewEmpty(): void {
  ui.previewKind.textContent = '—';
  ui.previewKind.className = 'kind-badge';
  ui.previewApp.textContent = 'No selection';
  ui.previewTime.textContent = '';
  ui.previewBody.replaceChildren(stateView('Nothing to preview', 'Select a result to see the full clip here.'));
  ui.previewMeta.replaceChildren();
}

async function renderPreview(): Promise<void> {
  const hit = currentHit();
  if (!hit) {
    state.previewId += 1;
    renderPreviewEmpty();
    return;
  }

  const request = ++state.previewId;
  ui.previewKind.className = `kind-badge${hit.kind === 'image' ? ' kind-image' : ''}`;
  ui.previewKind.textContent = kindLabel(hit.kind);
  ui.previewApp.textContent = hit.source_app || 'unknown app';
  ui.previewTime.textContent = relativeTime(hit.created_at);
  ui.previewBody.replaceChildren();
  ui.previewMeta.replaceChildren();

  const pastes = Number(hit.paste_count) || 0;
  ui.previewMeta.append(document.createTextNode(`#${hit.id}`), element('span', 'dot-separator', '·'));
  ui.previewMeta.append(document.createTextNode(`${pastes} paste${pastes === 1 ? '' : 's'}`));
  if (hit.source_title) {
    ui.previewMeta.append(element('span', 'dot-separator', '·'), document.createTextNode(hit.source_title));
  }
  if (hit.blob_hash) {
    ui.previewMeta.append(element('span', 'dot-separator', '·'), document.createTextNode(truncate(hit.blob_hash, 14)));
  }

  if (hit.kind === 'image' && hit.blob_hash) {
    const frame = element('div', 'image-frame');
    const image = document.createElement('img');
    image.alt = 'Clipboard screenshot';
    image.hidden = true;
    frame.append(image);
    const note = element('div', 'image-note', 'Loading image…');
    ui.previewBody.append(frame, note);

    const source = await call(() => api.getImage(hit.blob_hash as string), 'load image', true);
    if (request !== state.previewId || currentHit() !== hit) return;
    if (typeof source === 'string' && source) {
      image.src = source;
      image.hidden = false;
      note.textContent = hit.text ? 'Recognized text below' : 'No recognized text for this image.';
    } else {
      frame.remove();
      note.textContent = 'Image preview unavailable.';
    }
  }

  if (hit.text) {
    ui.previewBody.append(element('div', 'section-label', hit.kind === 'image' ? 'Recognized text' : 'Full text'));
    const block = element('div', `preview-text${hit.kind === 'html' ? ' is-code' : ''}`);
    appendHighlighted(block, hit.text, hit.terms);
    ui.previewBody.append(block);
  } else if (hit.kind !== 'image') {
    ui.previewBody.append(element('div', 'preview-text is-empty', 'Empty clip'));
  }

  if (hit.kind === 'html') {
    ui.previewBody.append(element('div', 'preview-note', 'HTML source shown as plain text.'));
  }
}

function updateFooter(result: SearchResponse | null): void {
  if (!result) {
    ui.footerCount.textContent = state.query ? 'Searching…' : 'No results';
    ui.footerTiming.textContent = state.query ? 'Waiting for results' : 'Type to search';
    ui.resultCount.textContent = '—';
    return;
  }
  const shown = Number.isFinite(result.count) ? result.count : result.hits.length;
  ui.footerCount.textContent = countLabel(shown);
  ui.footerTiming.textContent = `${Math.round(Number(result.tookMs) || 0)} ms`;
  ui.resultCount.textContent = String(shown);
}

function scheduleSearch(): void {
  state.query = ui.search.value.trim();
  state.searchId += 1;
  window.clearTimeout(debounceTimer);

  if (!state.query) {
    state.hits = [];
    state.selected = -1;
    renderEmptyState();
    void renderPreview();
    updateFooter(null);
    return;
  }

  updateFooter(null);
  renderMessage('Searching…', 'Looking through your clipboard history.');
  const request = state.searchId;
  debounceTimer = window.setTimeout(() => {
    void performSearch(state.query, request);
  }, 120);
}

async function performSearch(query: string, request: number): Promise<void> {
  const result = await call(() => api.search(query), 'search');
  if (request !== state.searchId) return;
  if (!result || !Array.isArray(result.hits)) {
    renderMessage('Search failed', 'Try a different query or check the Omoide service.');
    updateFooter(null);
    return;
  }

  state.hits = result.hits;
  state.selected = state.hits.length ? 0 : -1;
  renderResults();
  void renderPreview();
  updateFooter(result);
  if (!state.hits.length) {
    renderMessage('No matches', `Nothing found for “${truncate(query, 60)}”.`);
  }
}

function focusSearch(): void {
  try {
    ui.search.focus();
  } catch {
    window.requestAnimationFrame(() => ui.search.focus());
  }
}

function reportAck(result: Ack | null, success: string, failure: string): boolean {
  if (isAck(result) && result.ok) {
    if (result.warning) showToast(result.warning, 'warning');
    else showToast(success, 'success');
    return true;
  }
  showToast((result && result.error) || failure, 'error');
  return false;
}

async function pasteSelected(): Promise<void> {
  const hit = currentHit();
  if (!hit) {
    showToast('Select a result first');
    return;
  }
  focusSearch();
  const result = await call(() => api.paste(hit.id), 'paste this clip');
  if (result && result.ok === false) showToast(result.error || 'Could not paste this clip', 'error');
}

async function copySelected(): Promise<void> {
  const hit = currentHit();
  if (!hit) {
    showToast('Select a result first');
    return;
  }
  focusSearch();
  const result = await call(() => api.copyOnly(hit.id), 'copy this clip');
  reportAck(result, 'Copied to clipboard', 'Could not copy this clip');
}

async function togglePin(): Promise<void> {
  const hit = currentHit();
  if (!hit) {
    showToast('Select a result first');
    return;
  }
  focusSearch();
  const next = !hit.pinned;
  const result = await call(() => api.pin(hit.id, next), 'update pin');
  if (!reportAck(result, next ? 'Clip pinned' : 'Clip unpinned', 'Could not update pin')) return;
  hit.pinned = next;
  renderResults();
  void renderPreview();
}

async function deleteSelected(): Promise<void> {
  const hit = currentHit();
  if (!hit) {
    showToast('Select a result first');
    return;
  }
  focusSearch();
  const index = state.selected;
  const original = state.hits.slice();
  state.hits.splice(index, 1);
  state.selected = Math.min(index, state.hits.length - 1);
  ui.footerCount.textContent = countLabel(state.hits.length);
  ui.resultCount.textContent = String(state.hits.length);
  renderResults();
  void renderPreview();

  const result = await call(() => api.remove(hit.id), 'delete this clip');
  if (!isAck(result) || !result.ok) {
    state.hits = original;
    state.selected = index;
    renderResults();
    void renderPreview();
    showToast((result && result.error) || 'Could not delete this clip', 'error');
    return;
  }
  showToast('Clip deleted', 'success');
  void loadStats();
}

async function hideOverlay(): Promise<void> {
  await call(() => api.hide(), 'close overlay', true);
}

function storedTheme(): string | null {
  try {
    return window.localStorage.getItem('omoide.theme');
  } catch {
    return null;
  }
}

function applyTheme(theme: string | null): void {
  const value = theme === 'light' ? 'light' : 'dark';
  document.documentElement.dataset.theme = value;
  try {
    window.localStorage.setItem('omoide.theme', value);
  } catch {
    // The API also persists the theme; localStorage is only an immediate hint.
  }
}

async function toggleTheme(): Promise<void> {
  const next = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
  applyTheme(next);
  focusSearch();
  const result = await call(() => api.updateSettings({ theme: next }), 'save theme');
  if (!isAck(result) || !result.ok) showToast('Theme could not be saved', 'error');
}

function fillSettingsForm(settings: Settings): void {
  ui.hotkey.value = typeof settings.hotkey === 'string' ? settings.hotkey : '';
  ui.capture.checked = settings.capture_enabled !== false;
  ui.ocr.checked = settings.ocr_enabled === true;
  ui.storeTitles.checked = settings.store_titles === true;
  ui.redactAgent.checked = settings.redact_agent === true;
  ui.mcp.checked = settings.mcp_enabled === true;
  const retention = Number(settings.retention_days);
  ui.retention.value = Number.isFinite(retention) ? String(retention) : '30';
  ui.excluded.value = Array.isArray(settings.excluded_apps) ? settings.excluded_apps.join('\n') : '';
}

async function loadStats(): Promise<void> {
  const stats = await call(() => api.getStats(), 'load stats');
  if (!stats || typeof stats !== 'object') return;
  const number = (value: unknown): number => Number(value) || 0;
  const parts = [
    `${number(stats.total).toLocaleString()} clips`,
    `${number(stats.text).toLocaleString()} text`,
    `${number(stats.image).toLocaleString()} images`,
    `${number(stats.blocked).toLocaleString()} blocked`,
  ];
  if (stats.oldest_day) parts.push(`oldest ${stats.oldest_day}`);
  ui.statsLine.textContent = parts.join(' · ');
}

async function saveSettings(event: Event): Promise<void> {
  event.preventDefault();
  const parsedRetention = Number.parseInt(ui.retention.value, 10);
  const fallback = Number(state.settings?.retention_days);
  const patch: SettingsPatch = {
    hotkey: ui.hotkey.value.trim(),
    capture_enabled: ui.capture.checked,
    ocr_enabled: ui.ocr.checked,
    store_titles: ui.storeTitles.checked,
    redact_agent: ui.redactAgent.checked,
    mcp_enabled: ui.mcp.checked,
    retention_days: Number.isFinite(parsedRetention) && parsedRetention >= 0
      ? parsedRetention
      : Number.isFinite(fallback) ? fallback : 30,
    excluded_apps: excludedFromText(ui.excluded.value),
  };
  const result = await call(() => api.updateSettings(patch), 'save settings');
  if (!reportAck(result, 'Settings saved', 'Settings could not be saved')) return;
  state.settings = { ...state.settings, ...patch } as Settings;
  void loadStats();
}

function openDrawer(): void {
  state.settingsOpen = true;
  ui.drawer.classList.add('is-open');
  ui.drawer.setAttribute('aria-hidden', 'false');
  ui.settingsToggle.setAttribute('aria-expanded', 'true');
  void loadStats();
  ui.hotkey.focus();
}

function closeDrawer(): void {
  state.settingsOpen = false;
  ui.drawer.classList.remove('is-open');
  ui.drawer.setAttribute('aria-hidden', 'true');
  ui.settingsToggle.setAttribute('aria-expanded', 'false');
  focusSearch();
}

function renderOnboardingStep(): void {
  const step = state.onboardStep;
  const labels = ['What to capture', 'Choose your hotkey', 'Privacy, by default'];
  ui.onboardStepLabel.textContent = `Step ${step + 1} of 3 · ${labels[step] ?? ''}`;
  document.querySelectorAll<HTMLElement>('.onboarding-step').forEach((node) => {
    node.classList.toggle('is-active', Number(node.dataset.step) === step);
  });
  document.querySelectorAll<HTMLElement>('.onboarding-progress span').forEach((node, index) => {
    node.classList.toggle('is-active', index <= step);
  });
  ui.onboardBack.disabled = step === 0;
  ui.onboardNext.hidden = step === 2;
  ui.onboardFinish.hidden = step !== 2;
}

function openOnboarding(settings: Settings): void {
  ui.onboardCapture.checked = settings.capture_enabled !== false;
  ui.onboardOcr.checked = settings.ocr_enabled !== false;
  ui.onboardHotkey.value = settings.hotkey || 'ctrl+shift+v';
  state.onboardStep = 0;
  renderOnboardingStep();
  ui.onboarding.classList.add('is-open');
  ui.onboarding.setAttribute('aria-hidden', 'false');
  window.setTimeout(() => {
    (state.onboardStep === 1 ? ui.onboardHotkey : ui.onboardCapture).focus();
  }, 0);
}

function closeOnboarding(): void {
  ui.onboarding.classList.remove('is-open');
  ui.onboarding.setAttribute('aria-hidden', 'true');
  focusSearch();
}

async function finishOnboarding(): Promise<void> {
  const patch: SettingsPatch = {
    capture_enabled: ui.onboardCapture.checked,
    ocr_enabled: ui.onboardOcr.checked,
    hotkey: ui.onboardHotkey.value.trim() || 'ctrl+shift+v',
    onboarded: true,
  };
  const result = await call(() => api.updateSettings(patch), 'save your setup');
  if (!isAck(result) || !result.ok) {
    showToast((result && result.error) || 'Could not save your setup. Try again.', 'error');
    return;
  }
  state.settings = { ...state.settings, ...patch } as Settings;
  closeOnboarding();
  fillSettingsForm(state.settings);
  if (result.warning) showToast(result.warning, 'warning');
  else showToast('You are ready. Try searching for something you copied.', 'success');
}

function rowFromEvent(event: Event): HTMLElement | null {
  const target = event.target;
  return target instanceof Element ? target.closest<HTMLElement>('.result-row') : null;
}

function bindEvents(): void {
  ui.search.addEventListener('input', scheduleSearch);

  ui.onboardBack.addEventListener('click', () => {
    state.onboardStep = Math.max(0, state.onboardStep - 1);
    renderOnboardingStep();
  });
  ui.onboardNext.addEventListener('click', () => {
    state.onboardStep = Math.min(2, state.onboardStep + 1);
    renderOnboardingStep();
    if (state.onboardStep === 1) ui.onboardHotkey.focus();
  });
  ui.onboardFinish.addEventListener('click', () => {
    void finishOnboarding();
  });

  ui.results.addEventListener('mousedown', (event) => {
    if (rowFromEvent(event)) event.preventDefault();
  });
  ui.results.addEventListener('click', (event) => {
    const row = rowFromEvent(event);
    if (!row?.dataset.id) return;
    const index = state.hits.findIndex((hit) => String(hit.id) === row.dataset.id);
    if (index >= 0) selectIndex(index);
  });
  ui.results.addEventListener('dblclick', (event) => {
    if (rowFromEvent(event)) void pasteSelected();
  });

  document.addEventListener('keydown', (event) => {
    if (ui.onboarding.classList.contains('is-open')) {
      if (event.key === 'Escape') event.preventDefault();
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      if (state.settingsOpen) closeDrawer();
      else void hideOverlay();
      return;
    }
    if (state.settingsOpen) return;

    const target = event.target;
    const typingElsewhere =
      target instanceof HTMLElement &&
      target !== ui.search &&
      (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable);
    if (typingElsewhere) return;

    if (event.key === 'ArrowDown') {
      event.preventDefault();
      selectIndex(state.selected + 1, true);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      selectIndex(state.selected - 1, true);
    } else if (event.key === 'Home') {
      event.preventDefault();
      selectIndex(0, true);
    } else if (event.key === 'End') {
      event.preventDefault();
      selectIndex(state.hits.length - 1, true);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (event.ctrlKey || event.metaKey) void copySelected();
      else void pasteSelected();
    } else if ((event.ctrlKey || event.metaKey) && (event.key === 'p' || event.key === 'P')) {
      event.preventDefault();
      void togglePin();
    } else if (event.key === 'Delete') {
      event.preventDefault();
      void deleteSelected();
    }
  });

  ui.themeToggle.addEventListener('click', () => {
    void toggleTheme();
  });
  ui.settingsToggle.addEventListener('click', () => {
    if (state.settingsOpen) closeDrawer();
    else openDrawer();
  });
  ui.settingsClose.addEventListener('click', closeDrawer);
  ui.settingsForm.addEventListener('submit', (event) => {
    void saveSettings(event);
  });

  window.addEventListener('error', (event) => {
    if (event.message) showToast(`Unexpected error: ${event.message}`, 'error');
  });
  window.addEventListener('unhandledrejection', (event) => {
    event.preventDefault();
    showToast('Something went wrong', 'error');
  });
}

export async function initUi(): Promise<void> {
  if (state.started) return;
  state.started = true;
  window.omoideFocus = focusSearch;
  bindEvents();
  applyTheme(storedTheme());
  renderEmptyState();
  void renderPreview();
  updateFooter(null);
  focusSearch();

  const settings = await call(() => api.getSettings(), 'load settings');
  let needsOnboarding = false;
  if (settings && typeof settings === 'object') {
    state.settings = settings as Settings;
    applyTheme(settings.theme);
    fillSettingsForm(state.settings);
    needsOnboarding = settings.onboarded !== true;
    if (needsOnboarding) openOnboarding(state.settings);
  }
  await loadStats();
  if (!needsOnboarding) focusSearch();
}
