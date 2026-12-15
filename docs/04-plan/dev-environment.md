# Development Environment

## 1. Install (Windows 10/11 x64)

| Tool | Notes |
|---|---|
| Microsoft C++ Build Tools | "Desktop development with C++" workload (Tauri and bundled SQLite need MSVC) |
| WebView2 Runtime | Already present on Windows 11 and updated Windows 10 |
| Rust via `rustup` | The toolchain in `rust-toolchain.toml` installs automatically on first `cargo` call |
| Node.js LTS | Then `corepack enable` so the pinned pnpm version is used |
| Cargo tools | `cargo install cargo-nextest cargo-deny cargo-llvm-cov` (the Tauri CLI comes from `ui/package.json`, `@tauri-apps/cli`) |
| Playwright browsers | `pnpm -C ui exec playwright install chromium` |
| Git | |

Linux works for the core crates (`sl-domain`, `sl-app`, `sl-infra-sqlite`), the HTTP dev backend and the desktop shell (a `.deb` build and a headless launch test). Raw printing (spike S2) is built and tested on Windows only.

**Linux desktop packages** (Ubuntu 24.04 or newer; the same list the CI `desktop` job installs):

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev \
  libayatana-appindicator3-dev libxdo-dev patchelf xvfb
```

`xvfb` is only for the headless launch test (`xvfb-run`). On Windows the desktop shell needs the WebView2 Runtime, which Windows 10 (updated) and Windows 11 already have.

## 2. Everyday commands

| Task | Command |
|---|---|
| Desktop app with hot reload | `pnpm -C ui tauri:dev` (runs `pnpm -C ui dev:tauri`, which starts Vite with `VITE_TRANSPORT=tauri` on `127.0.0.1:5173`, then the window) |
| Desktop UI bundle only | `pnpm -C ui build:tauri` (writes `ui/dist-tauri`, the folder the app embeds) |
| Desktop installer | Windows: `pnpm -C ui tauri:build --bundles nsis` (NSIS, per-machine, WebView2 offline installer). Linux: `pnpm -C ui tauri:build --bundles deb`. Output in `target/release/bundle/` |
| Desktop shell check | `cargo clippy -p storeline-desktop --all-targets -- -D warnings` |
| Browser dev mode (HTTP transport) | `cargo run -p sl-server -- --dev` and `VITE_TRANSPORT=http pnpm -C ui dev` |
| Serve the built UI + API (one binary) | `pnpm -C ui build && cargo run -p sl-server --features embed-ui` |
| All Rust tests | `cargo nextest run --workspace` |
| One crate | `cargo nextest run -p sl-domain` |
| Regenerate TS contract | `cargo xtask codegen` |
| Full local CI | `cargo xtask ci` (includes `cargo deny` and the UI checks when installed) |
| Search performance gate | `cargo nextest run -p sl-infra-sqlite --release --run-ignored only -E 'test(nfr_per_001)'` |
| CI-style test run (JUnit in `target/nextest/ci/`) | `cargo nextest run --workspace --profile ci` |
| UI checks | `pnpm -C ui check`, `pnpm -C ui lint`, `pnpm -C ui test` |
| Import dry run | `cargo run -p sl-cli -- import --source legacy/raw-data/BAJAJ --target target/import-test.db --dry-run` |
| Integrity check | `cargo run -p sl-cli -- check --db <file>` |
| Release archive for this OS (UI + `sl-server` + `sl-cli`, with `SHA256SUMS`) | `cargo xtask release` (`--dry-run` to preview; output in `target/release-artifacts/`) |

The UI transport is chosen with `VITE_TRANSPORT`: `mock` (the default, for the prototype and Firebase preview), `http` (the dev backend) or `tauri` (the desktop app, through `invoke`). Inside the Tauri webview the transport is `tauri` even without the variable. The desktop app keeps the session in Rust, so the UI never holds a token in that mode.

The desktop app (`storeline-desktop`) uses the same data-folder rule as `sl-server`, with one override: `STORELINE_DATA_DIR=<folder>` sets the folder (useful for a throw-away run). Its log is `logs/desktop.log.<date>` in that folder. A second launch focuses the running window and exits before it opens the database or writes a log (single instance; verified on Linux only, see §6). `sl-server` listens on `127.0.0.1:8787` and the Vite dev server proxies `/api` to it, so the two are same-origin. Data goes to `target/dev-data/` in dev builds. Release builds use `%ProgramData%\Storeline` on Windows and `$XDG_DATA_HOME/storeline` (else `~/.local/share/storeline`) on Linux, unless `--data-dir` is given. On Windows the installer grants the built-in Users group Modify rights on that folder (SEC-010, `src-tauri/windows/installer-hooks.nsh`): a file created by one Windows user is otherwise not writable by another. The grant is written by the installer and is not yet verified on a Windows PC (see §6). The server binds to `127.0.0.1` only; `--allow-lan` is the explicit opt-in for another address and runs plain HTTP until LAN mode (SEC-012) exists. Label output goes to `<data dir>/print-out` (`--print-out-dir`). Release archives and versioning: [tech-stack.md](tech-stack.md) §9 and [CONTRIBUTING.md](../../CONTRIBUTING.md).

## 3. Local data

| Path | Use |
|---|---|
| `%ProgramData%\Storeline\` | Installed app data. In dev builds, `target/dev-data/` is used instead so a developer never touches a real shop database |
| `legacy/` | Old system and data. Read-only; see [legacy/README.md](../../legacy/README.md) |
| `legacy/extracted/buddhika.db` | Old data converted to SQLite, for quick queries and for building realistic test fixtures |

Test fixtures built from legacy data must be anonymised (names, phones, addresses replaced) before they are committed.

## 6. Verification status (desktop shell, slice 8)

What is checked, and how. A row marked **not verified** needs a real Windows PC or a GitHub run before it counts as done.

| Check | Status | Evidence |
|---|---|---|
| Every contract command is a Tauri command, allowed by the generated capability; the permission list matches `sl-contract` | Verified on Linux | `cargo xtask check-tauri` (also in `cargo xtask ci` and the CI `desktop` job); a negative test showed it fails on an extra and a missing entry |
| Tauri invoke path: registration, session gate, token kept in Rust, login replaces the previous session on the server, `AUTH_REQUIRED` clears the stored token, panic detail logged under `error_id` | Verified on Linux | `cargo nextest run -p sl-adapter-tauri` (unit tests and the mock-runtime IPC tests) |
| Webview UI: restore uses `auth_session` (not a prototype helper) outside the mock; no `proto_*` call on Tauri or HTTP; prototype tools off in the desktop build | Verified on Linux | `pnpm -C ui test` (`client.test.ts`, `runtime.test.ts`, `session.svelte.test.ts`, `CredentialsForm.test.ts`) |
| Start-up under xvfb: opens the database, starts logging, `app_status` answered through the webview invoke (`smoke app_status ok`) | Verified on Linux | manual run of a debug build with `tauri/custom-protocol` under `dbus-run-session` and `xvfb-run`; the release job repeats it on GitHub (not yet run there) |
| Single instance: a second launch exits after about 1 s, leaves `shop.db` untouched, the first instance keeps running, and only one start-up line is logged | Verified on Linux | same manual run (second launch under the same D-Bus session) |
| Start-up failure (database cannot open): error logged, native message box shown | Partly verified | the error is logged and the process waits in the message box; dismissing the box was not automated (no `xdotool` here) |
| NSIS hook compiles (`makensis` 3.10, warnings as errors) | Verified (compile only) | compiled with the hook included and `NSIS_HOOK_POSTINSTALL` expanded; the NSIS binary on Linux needed a path shim to find its stubs |
| NSIS hook runs on a per-machine install: `%ProgramData%\Storeline` is created and `icacls` grants `BUILTIN\Users` Modify | **Not verified** | needs a Windows install as administrator. Expected: `icacls "C:\ProgramData\Storeline"` lists `BUILTIN\Users:(OI)(CI)(M)`, and a second Windows user can save data and open it |
| Single instance on Windows (named mutex and pipe in the plugin) | **Not verified** | needs two launches on Windows |
| Window: 1366 × 768 default, minimum 1024 × 600, fits the usable area of a 1366 × 768 screen | **Not verified** | needs a 1366 × 768 screen. The default is 1366 × 768 as specified, so the window is taller than the usable area (title bar and taskbar, about 70 px) and needs a resize or a maximise |
| Installers build: `.deb` (Linux) and NSIS (Windows, `tauri build --bundles nsis`) | **Not verified here** | the `desktop` job in `release.yml` builds both. The Windows bundle is built on `windows-latest` and has not run yet |
| Publish gating (pre-release with a failed desktop job publishes archives only; a tag needs the desktop job) | **Not verified** | the workflow YAML parses; the conditions need a GitHub run (a push to `main` with the desktop job failing, and a tag) |
| Authenticode signing | Not configured | the signing step runs only with the `WINDOWS_CODESIGN_PFX_*` secrets; without them the installer is unsigned |
| Vite dev server in Tauri mode binds `127.0.0.1` only; the default mode keeps Vite's host | Verified by reading the config | `ui/vite.config.ts`; the Playwright baseURL (`localhost`) is unchanged and its run was not repeated here |
