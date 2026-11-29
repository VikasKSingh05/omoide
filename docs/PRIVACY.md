# Privacy and security

Omoide is local-first in the literal sense: there is no account, sync service, telemetry endpoint, update check, or remote asset in the shipped overlay.

## Local data

- Data directory: `%APPDATA%\Omoide`, or `OMOIDE_HOME` when set.
- Contents: `settings.json`, the SQLite database/FTS index, and image blobs.
- Retention removes old clips using the configured `retention_days` value on startup and after settings changes.
- Uninstalling the app does not delete this directory; remove it manually if you want all history gone.

## Capture rules

- Password managers and credential-like applications are skipped by source name.
- Clip text matching private keys, provider tokens, JWTs, or `password/secret/token/api_key = value` patterns is blocked before storage.
- Blocked clips keep only a redacted placeholder and drop HTML/image payloads.
- Window titles are off by default. Only the application name is used for ranking unless `store_titles` is enabled.
- You can pause capture from the tray or Settings without quitting the app.

## OCR

Screenshots are read with `Windows.Media.Ocr`, a local Windows API. Image bytes and recognized text stay on the machine. No ONNX bundle, cloud OCR, or remote model download is used.

## Agent access

MCP is disabled by default. Enabling it does not grant write access: the only tools are read-only search/get/recent/stats. Every result is wrapped as untrusted clipboard data and re-redacted before it leaves the process. The desktop installer ships only the overlay; the MCP binary must be installed or run from source.

## Webview boundary

The Tauri window is frameless, hidden by default, and always on top only while summoned. `withGlobalTauri` is off, capabilities are limited to core commands and hotkey registration, and the CSP blocks remote scripts, styles, and network connections. Clipboard content is inserted through text nodes, so copied HTML can never execute in the overlay.
