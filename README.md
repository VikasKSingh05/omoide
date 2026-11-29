# Omoide

Local-first, content-searchable clipboard history for Windows.

Omoide remembers what was in your clipboard — commands, URLs, error text, and text inside screenshots — and finds it again without an account, cloud service, or telemetry. It is a Rust/Tauri v2 rewrite that keeps the original SQLite data format and `settings.json` so existing history survives the upgrade.

## Product rules

- Windows 10/11, local-only, no account, no sync, no telemetry
- offline OCR with `Windows.Media.Ocr`; nothing is uploaded
- keyboard-first overlay designed against the Windows Fluent and WAI-ARIA combobox/listbox patterns
- secret blocking and capture-time redaction before anything is stored
- opt-in, read-only stdio MCP tools; disabled by default
- current-user NSIS installer; MCP is source-install only

## Keyboard

| Key | Action |
| --- | --- |
| configured hotkey (default `ctrl+shift+v`) | show the overlay and remember the previous window |
| `↑` / `↓` | move selection |
| `Home` / `End` | first / last result |
| `Enter` | paste into the previous window |
| `Ctrl+Enter` | copy without pasting |
| `Ctrl+P` | pin or unpin the selected clip |
| `Delete` | delete the selected clip |
| `Esc` | close settings or hide the overlay |

## Repository layout

```text
crates/omoide-core    settings, SQLite/FTS5 store, search, ranking, capture, paste, MCP protocol
crates/omoide-windows clipboard, provenance, key injection, and Windows.Media.Ocr providers
apps/desktop          Tauri v2 shell and strict TypeScript overlay
apps/cli              local `omoide` command-line sibling
apps/mcp              opt-in stdio MCP binary (source install only)
assets                source icon used to generate Tauri icons
docs                  architecture, privacy, benchmarks, release gates
```

## Build and verify

Prerequisites: Rust stable with `rustfmt`/`clippy`, a Windows linker, Node 20+, and WebView2.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p omoide-core --bin eval_ranking
cargo run -p omoide-core --bin eval_relevance

cd apps/desktop/frontend
npm ci
npm run check
npm test
npm run build
```

Build the desktop installer from `apps/desktop`:

```powershell
.\frontend\node_modules\.bin\tauri.cmd build
```

The installer is written to `target/release/bundle/nsis/Omoide_2.0.0_x64-setup.exe`. CI builds it and uploads it with a SHA-256 checksum. See [docs/RELEASE_CHECKLIST.md](docs/RELEASE_CHECKLIST.md) for the manual gates that must pass before a tag or release.

## Data and privacy

Data lives under `%APPDATA%\Omoide` (or `OMOIDE_HOME` when set). The SQLite database, FTS index, `settings.json`, and blobs keep the v1 layout. Details are in [docs/PRIVACY.md](docs/PRIVACY.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Documentation

- [Install](docs/INSTALL.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Privacy and security](docs/PRIVACY.md)
- [Benchmarks](docs/BENCHMARKS.md)
- [Releasing](docs/RELEASING.md)
- [Release checklist](docs/RELEASE_CHECKLIST.md)
- [Changelog](CHANGELOG.md)

UI references: [Windows App Design](https://learn.microsoft.com/en-us/windows/apps/design/), [Fluent 2](https://fluent2.microsoft.design/), [ARIA combobox](https://www.w3.org/WAI/ARIA/apg/patterns/combobox/), [ARIA listbox](https://www.w3.org/WAI/ARIA/apg/patterns/listbox/).
