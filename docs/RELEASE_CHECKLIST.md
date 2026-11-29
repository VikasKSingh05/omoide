# Release checklist

Do not tag or publish a GitHub release until every automated gate and every manual GUI item below passes. Scripted UI automation is useful for regression coverage but is not proof of a real paste target.

## Automated gates

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo run -p omoide-core --bin eval_ranking` reports no misses
- [ ] `cargo run -p omoide-core --bin eval_relevance` reports no misses
- [ ] `npm run check`, `npm test`, and `npm run build` in `apps/desktop/frontend`
- [ ] Frozen native smoke exits 0 and writes `ok: clip 1, 1 hit(s), 1 stored`
- [ ] `tauri build` produces the NSIS installer
- [ ] Installer has a SHA-256 checksum uploaded with it

Frozen smoke command:

```powershell
$env:OMOIDE_HOME = "$env:TEMP\omoide-smoke-home"
$env:OMOIDE_SELFTEST = '1'
$env:OMOIDE_SELFTEST_OUT = "$env:TEMP\omoide-selftest.txt"
cargo run -p omoide-desktop
Get-Content $env:OMOIDE_SELFTEST_OUT
```

## Real GUI paste matrix

Verify with the built installer, not a scripted browser test. For each target, copy a unique marker first, summon the overlay with the hotkey, search for the marker, press `Enter`, and confirm the marker lands in the original target. Repeat the hotkey twice in a row to confirm the previous window is still restored correctly.

| Target | First paste | Repeated hotkey |
| --- | --- | --- |
| VS Code editor | [ ] | [ ] |
| Chrome address bar | [ ] | [ ] |
| Chrome text field | [ ] | [ ] |
| Windows Terminal / PowerShell | [ ] | [ ] |
| Notepad | [ ] | [ ] |

Also confirm:

- [ ] Tray Show, Pause capture, Resume capture, and Quit behave correctly.
- [ ] On first launch, the 3-step onboarding can be completed and is not shown again.
- [ ] Dark/light theme toggle persists.
- [ ] Pin, unpin, copy-only, and delete work from the palette.
- [ ] A password-manager or secret-looking clip is not stored.
- [ ] An image with visible text is searchable by that text.
- [ ] `omoide-mcp` refuses to start until MCP is enabled; read-only tools work after opt-in.

## Installer gates

- [ ] Installer runs as current user and creates Desktop/Start menu entries.
- [ ] The app starts hidden and the hotkey summons it.
- [ ] Existing `%APPDATA%\Omoide` history and settings survive an upgrade from v1.
- [ ] Uninstalling leaves local data intact and does not remove unrelated files.

## Publishing

Only after all boxes are checked:

1. Ensure `main` is clean, linear, and Rust-only.
2. Create a version tag matching `Cargo.toml` and `tauri.conf.json`.
3. Attach the NSIS `.exe` and its `.sha256` file to the release.
4. State in the release notes that MCP is source-install only and disabled by default.
