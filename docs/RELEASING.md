# Releasing

Releases are built from the Rust workspace by GitHub Actions. Do not tag or publish until every automated gate and every real-GUI item in [RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md) passes.

## Pre-flight

1. Confirm `Cargo.toml`, `apps/desktop/src-tauri/tauri.conf.json`, and `apps/desktop/frontend/package.json` all say `2.0.0`.
2. Update `CHANGELOG.md` with the release date and user-visible changes.
3. Run the local gates:
   ```powershell
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo run -p omoide-core --bin eval_ranking
   cargo run -p omoide-core --bin eval_relevance
   ```
4. Run the frontend gates:
   ```powershell
   cd apps/desktop/frontend
   npm ci
   npm run check
   npm test
   npm run build
   ```
5. Run the frozen native smoke test and complete the GUI matrix with the built installer, not a scripted browser test.

## Build the installer

From `apps/desktop`:

```powershell
.\frontend\node_modules\.bin\tauri.cmd build
```

The NSIS installer is written to `target/release/bundle/nsis/Omoide_2.0.0_x64-setup.exe`. Generate its checksum:

```powershell
Get-FileHash .\target\release\bundle\nsis\Omoide_2.0.0_x64-setup.exe -Algorithm SHA256
```

CI runs the same build and uploads the installer plus a `.sha256` file.

## Publish

Only after the checklist is complete:

1. Ensure `main` is clean, linear, and Rust-only, with no tags or releases already pointing at old Python history.
2. Create a version tag that matches the workspace and Tauri versions.
3. Attach the NSIS `.exe` and its `.sha256` file to the release.
4. State in the release notes that MCP is source-install only and disabled by default.
5. State that the desktop app requires the Microsoft Edge WebView2 Runtime and does not download it automatically.

The Python v1 patch is not part of the Rust release and must not be re-added to the repository without an explicit parity and approval decision.
