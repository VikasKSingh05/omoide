# Architecture

Omoide is a local Windows application. Rust owns all state; the webview is a thin view that calls typed Tauri commands.

## Crates

- `omoide-core` is platform-neutral. It owns settings, the SQLite/FTS5 store, query parsing, ranking, sanitization, capture orchestration, paste sequencing, the CLI-facing API, and the MCP JSON-RPC protocol.
- `omoide-windows` implements the platform traits with Win32 clipboard APIs, foreground-window provenance, key injection, and `Windows.Media.Ocr`.
- `omoide-desktop` is the Tauri v2 shell. It manages the tray, global shortcut, hidden always-on-top window, capture thread, and command handlers.
- `apps/cli` and `apps/mcp` are thin binaries over `omoide-core`. The MCP binary is not bundled into the desktop installer.

## Capture path

1. A dedicated thread polls the Win32 clipboard sequence number. On change, it reads unicode text, CF_HTML, or CF_DIB.
2. The foreground app is recorded **before** the overlay is shown; titles are only stored when `store_titles` is enabled.
3. Secret-looking sources and known password managers are blocked. Blocked clips keep only redacted text and never keep HTML or image bytes.
4. Images are optionally OCR'd locally. Recognized text is indexed like normal text.
5. Text is truncated to configured limits and written to SQLite with a content hash used for dedupe.

The capture loop updates its sequence number even while paused, so resuming does not replay the clipboard change that happened while paused.

## Search and ranking

The store keeps the exact v1 tables and FTS5/trigram triggers. Queries support words, phrases, and `app:`, `kind:`, and `since:` filters. Ranking is deterministic:

```text
3.0 * capped_bm25
+ 2.0 * substring match
+ 2.0 * log1p(paste_count)
+ 1.5 * 14-day recency decay
+ 1.0 * same foreground app
+ 4.0 * pinned
- 10.0 * blocked
```

`cargo run -p omoide-core --bin eval_ranking` evaluates this formula against a fixed corpus and exits non-zero on regressions. `cargo run -p omoide-core --bin eval_relevance` runs the same kind of MRR/Recall check against a checked-in labelled query set; the checked-in labels are explicitly synthetic, and the harness accepts a replacement JSON file for human-labelled data.

## Paste path

Paste is intentionally sequenced, not a single OS call:

1. The selected clip's text is registered with the capture suppressor.
2. The overlay is hidden.
3. The stored text or blob is written to the clipboard.
4. The previously remembered window is focused.
5. `Ctrl+V` is sent to that window.
6. The paste count is recorded.

This write → focus → paste order is what preserves the target window when the hotkey is pressed repeatedly.

## Desktop security boundary

- `withGlobalTauri` is disabled; the frontend imports `@tauri-apps/api/core` explicitly.
- The frontend can only call the commands generated in `app.rs`. There is no Tauri SQL plugin.
- Capabilities grant `core:default` plus global-shortcut register/unregister only.
- No `http`, `shell`, `fs`, network, store, or dialog plugin is enabled.
- CSP allows only same-origin assets, `data:`/`asset:` images, inline style tags from Vite, and Tauri IPC. No remote script or stylesheet is permitted.
- Clip text is rendered with `textContent`/DOM nodes. HTML clips are shown as plain text; no `innerHTML` is used for clip data.
- Before Tauri creates the window, a native preflight checks the standard WebView2 install locations. A missing runtime produces a Win32 message box with manual install instructions; the app never downloads the runtime automatically.

## MCP boundary

`apps/mcp` speaks line-delimited JSON-RPC over stdio and exposes only `search_clips`, `get_clip`, `recent_clips`, and `clip_stats`. Results are wrapped in `<clipboard-data>` with an explicit untrusted-content warning, re-run through the sanitizer, capped at 20 results and 4,000 characters per clip, and never include write or delete tools. List tools accept an opaque `cursor` and return `nextCursor` when another page exists. It is off unless `mcp_enabled=true` in settings or `OMOIDE_MCP_ENABLED=1` is set for a one-off run.

## Persistence compatibility

`OMOIDE_HOME` overrides the data directory; otherwise the app uses `%APPDATA%\Omoide`, then `~/.omoide`. The following are unchanged from v1:

- `settings.json` keys and defaults
- SQLite schema, FTS5 tables, and trigram triggers
- blob files and their SHA-256 digests
- clip columns, including provenance and paste counters

Content hash is UTF-8 text bytes, then `\0html\0` plus HTML bytes when present, then `\0image\0` plus raw RGBA bytes when present.
