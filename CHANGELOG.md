# Changelog

## 2.0.0 — Unreleased

The Rust/Tauri v2 rewrite keeps the v1 SQLite/FTS5 data, `settings.json`, blobs, and clip rows.

- Windows-first, local-only clipboard capture with provenance, secret blocking, redaction, retention cleanup, and blob garbage collection.
- FTS5/trigram search with deterministic ranking, filters, pinned clips, paste counts, and image OCR through `Windows.Media.Ocr`.
- Keyboard-first Fluent overlay with ARIA combobox/listbox semantics, onboarding, theme persistence, tray controls, and the configured global hotkey.
- Read-only stdio MCP server with `search_clips`, `get_clip`, `recent_clips`, and `clip_stats`; disabled by default and source-install only. List tools now support opaque cursor pagination.
- Local CLI for search, recent clips, stats, pinning, deletion, and MCP.
- Native WebView2 preflight message when the runtime is missing; the app never downloads it automatically.
- Saved hotkeys that cannot be registered remain in settings and report a warning while the tray stays usable.
- Synthetic ranking and relevance regression harnesses, a 100k-clip benchmark, and a CI-built NSIS installer with a SHA-256 checksum.

Real-GUI paste, tray, installer, upgrade, and MCP-client gates remain pending in [docs/RELEASE_CHECKLIST.md](docs/RELEASE_CHECKLIST.md). Do not publish 2.0.0 until they pass.
