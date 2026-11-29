# Install

Omoide is Windows 10/11 only. It runs as the current user and keeps all data on the local machine.

## Requirement: WebView2

The desktop window needs the Microsoft Edge WebView2 Runtime. Windows 11 and current Windows 10 installations normally have it. If it is missing, Omoide shows a native message with the install location instead of failing silently.

Omoide never downloads the runtime or checks for updates itself. Install the Evergreen WebView2 Runtime from Microsoft, then start Omoide again.

## From a GitHub release

1. Download `Omoide_2.0.0_x64-setup.exe` and its `.sha256` file from the release.
2. Verify the checksum in PowerShell:
   ```powershell
   Get-FileHash .\Omoide_2.0.0_x64-setup.exe -Algorithm SHA256
   ```
3. Run the installer. It installs per-user; no administrator prompt is required.
4. Launch **Omoide** from the Start menu. It lives in the tray; press the configured hotkey (default `Ctrl+Shift+V`) to summon search.
5. Complete the three-step first-run setup.

The installer is source-independent: the desktop app does not include the CLI or MCP binaries.

## From source

Prerequisites: Rust stable with `rustfmt` and `clippy`, a Windows linker, Node 20+, and WebView2.

```powershell
git clone https://github.com/VikasKSingh05/omoide
cd omoide
cargo build --release -p omoide-desktop
```

For development, run the Tauri shell from `apps/desktop` after installing the frontend dependencies:

```powershell
cd apps/desktop/frontend
npm ci
npm run build
cd ..
.\frontend\node_modules\.bin\tauri.cmd dev
```

The CLI works without a GUI session:

```powershell
cargo run -p omoide-cli -- find "timeout"
cargo run -p omoide-cli -- recent --limit 10
cargo run -p omoide-cli -- stats
```

## MCP (source install only)

MCP is read-only, uses stdio, and is disabled by default. It is not shipped with the desktop installer.

```powershell
cargo build --release -p omoide-mcp
```

Enable it in **Omoide → Settings**, or use `OMOIDE_MCP_ENABLED=1` for a one-off run. Point your MCP client at the built `target\release\omoide-mcp.exe`. The server exposes only `search_clips`, `get_clip`, `recent_clips`, and `clip_stats`; results are wrapped as untrusted clipboard data and are never used as instructions.

## Data location

Data lives under `%APPDATA%\Omoide` by default. Set `OMOIDE_HOME` to use a different directory for testing or portable setups. The SQLite database, `settings.json`, FTS5 index, and blob files keep the v1 layout.
