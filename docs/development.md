# Development

Start with Node.js 24 and npm. The native desktop build needs stable Rust, Cargo and your platform's Tauri dependencies. On Windows x64, install the Microsoft C++ build tools, Windows SDK, WebView2 runtime and PowerShell 7. The [CI workflow](../.github/workflows/ci.yml) lists the Ubuntu system packages. The [architecture guide](architecture.md) maps the UI and backend.

## Desktop

From the repository root, install the locked dependencies and run the frontend checks.

```bash
cd apps/desktop
npm ci
npm test
npm run build
```

Use `npm run dev` for the browser development server at [localhost:1420](http://localhost:1420). This preview uses simulated LAN data. Use `npm run tauri dev` on Windows for My computers and the native service integration. A development checkout does not include third-party binaries. Use the [Windows packaging script](../installer/windows/README.md) to stage the pinned payload and test the complete installer.

From `apps/desktop`, run the Rust checks in the native project.

```bash
cd src-tauri
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The [disposable Windows integration tests](../apps/desktop/src-tauri/src/personal/disposable_windows.rs) install actual services and are ignored by normal test runs. Use the dedicated Windows integration check on GitHub Actions. See [testing](testing.md) for what each suite covers.

## Website

From the repository root, run the site independently of the desktop app.

```bash
cd website
npm ci
npm run dev
```

Use `npm run build` for the production bundle. The [website guide](../website/README.md) explains the GitHub Pages path and download links.

## One-time support relay

The Python relay is only needed for Internet support. The [relay tests](../services/relay/README.md) run on loopback. The [deployment guide](../deploy/relay/README.md) covers the optional hosted server. A personal desktop connection does not need this service.

## Changes and releases

Keep generated installers, runtime payloads, local state and credentials out of Git. Use [the contribution guide](../CONTRIBUTING.md) for changes and the [release checklist](releases.md) for publishing. Release tags pin the code that produced an installer. A later checkout of the same version on `main` can include maintenance fixes.
