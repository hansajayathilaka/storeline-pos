# Development Environment

## 1. Install (Windows 10/11 x64)

| Tool | Notes |
|---|---|
| Microsoft C++ Build Tools | "Desktop development with C++" workload (Tauri and bundled SQLite need MSVC) |
| WebView2 Runtime | Already present on Windows 11 and updated Windows 10 |
| Rust via `rustup` | The toolchain in `rust-toolchain.toml` installs automatically on first `cargo` call |
| Node.js LTS | Then `corepack enable` so the pinned pnpm version is used |
| Cargo tools | `cargo install tauri-cli cargo-nextest cargo-deny cargo-llvm-cov` |
| Playwright browsers | `pnpm -C ui exec playwright install chromium` |
| Git | |

Linux works for the core crates (`sl-domain`, `sl-app`, `sl-infra-sqlite`) and the HTTP dev backend; the desktop app and raw printing are built and tested on Windows.

## 2. Everyday commands

| Task | Command |
|---|---|
| Desktop app with hot reload | `cargo tauri dev` |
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
| Windows installer (later, slice 8) | `cargo tauri build` |

The UI transport is chosen with `VITE_TRANSPORT` (`mock` by default for the prototype/Firebase preview; `http` talks to the dev backend). `sl-server` listens on `127.0.0.1:8787` and the Vite dev server proxies `/api` to it, so the two are same-origin. Data goes to `target/dev-data/` in dev builds. Release builds use `%ProgramData%\Storeline` on Windows and `$XDG_DATA_HOME/storeline` (else `~/.local/share/storeline`) on Linux, unless `--data-dir` is given. On Windows the installer must give the app's user group Modify rights on that folder (SEC-010): a file created by one Windows user is otherwise not writable by another. The server binds to `127.0.0.1` only; `--allow-lan` is the explicit opt-in for another address and runs plain HTTP until LAN mode (SEC-012) exists. Label output goes to `<data dir>/print-out` (`--print-out-dir`). Release archives and versioning: [tech-stack.md](tech-stack.md) §9 and [CONTRIBUTING.md](../../CONTRIBUTING.md).

## 3. Local data

| Path | Use |
|---|---|
| `%ProgramData%\Storeline\` | Installed app data. In dev builds, `target/dev-data/` is used instead so a developer never touches a real shop database |
| `legacy/` | Old system and data. Read-only; see [legacy/README.md](../../legacy/README.md) |
| `legacy/extracted/buddhika.db` | Old data converted to SQLite, for quick queries and for building realistic test fixtures |

Test fixtures built from legacy data must be anonymised (names, phones, addresses replaced) before they are committed.
