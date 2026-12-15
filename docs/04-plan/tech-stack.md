# Tech Stack Plan

Every tool, library and format the build uses, why each was chosen, and how the parts fit together. The architecture rules this plan implements are in [architecture.md](../02-architecture/architecture.md).

**Version policy:** use the latest stable release of each tool when the project starts, then pin it (`rust-toolchain.toml`, `Cargo.lock`, `pnpm-lock.yaml`, `packageManager` in `package.json`). Upgrades are deliberate changes with their own commit, never side effects.

## 1. Summary

| Layer | Choice | Why |
|---|---|---|
| Language (core) | Rust, stable toolchain, edition 2024 | Correctness of money and stock rules; one native binary; no runtime to install |
| Desktop shell | Tauri 2 | Small installer, uses the Windows WebView2 already on Windows 10/11, Rust backend in-process |
| UI | Svelte 5 (runes) + Vite + TypeScript (strict) | Fast, small bundle, simple reactivity for keyboard-heavy forms |
| UI package manager | pnpm | Fast, strict, lockfile |
| Database | SQLite 3 (bundled) via `rusqlite` | Embedded, single file, online backup API, FTS5 search, no server to run |
| Migrations | `rusqlite_migration` (SQL files embedded in the binary) | Versioned, runs at start-up after an automatic backup |
| Rust → TS types | `ts-rs` in `sl-contract` | Framework-neutral, so the Tauri and HTTP adapters share one contract |
| LAN server (optional) | `axum` + `tokio` | Same commands over `POST /api/<command>` |
| Money / quantity | Own newtypes over `i64` (cents, thousandths, basis points) | No floating point anywhere; `rust_decimal` only for FIFO intermediates |
| Dates and times | `time` crate | Matches `Date` / `OffsetDateTime` in data-conventions; Sri Lanka is a fixed +05:30 offset with no DST |
| Password hashing | `argon2` (Argon2id) | SEC-002 |
| Logging | `tracing` + `tracing-subscriber` + `tracing-appender` (daily rolling files) | Structured logs, 30-day retention |
| Errors | `thiserror` in libraries; `anyhow` only in `sl-cli` and `xtask` | Typed errors map cleanly to `ApiError` codes |
| Printing | Own ESC/P + ESC/POS byte writers; `windows` crate for raw spooler printing; `barcoders` for EAN-13 / Code 128; A4/A5 PDF engine chosen by spike S3 | Dot-matrix and thermal need raw bytes; A4/A5 need real layout |
| Rust tests | `cargo-nextest`, `proptest`, `insta`, `rstest`; coverage with `cargo-llvm-cov` | Fast runs, property tests for FIFO, snapshot tests for prints and reports |
| UI tests | Vitest + `@testing-library/svelte`; Playwright for keyboard flows | Component tests on the mock transport; end-to-end flows on the HTTP transport |
| Quality gates | `rustfmt`, `clippy -D warnings`, `cargo-deny`, `svelte-check`, ESLint, Prettier | Same checks locally and in CI |
| Build helper | `xtask` crate (`cargo xtask <task>`) | One place for codegen, dependency-direction check, CI, release |
| Installer | Tauri bundler, NSIS, per-machine, WebView2 offline installer embedded | Shop PCs may have no internet at install time |

## 2. Repository layout

```
storeline/
├─ Cargo.toml                 workspace (members below), shared lints and profiles
├─ rust-toolchain.toml        pinned stable toolchain + rustfmt, clippy
├─ deny.toml                  cargo-deny: licences, advisories, duplicate versions
├─ crates/
│  ├─ sl-domain/              pure rules, value objects (no I/O)
│  ├─ sl-app/                 use-case services, ports (traits), authorisation
│  ├─ sl-contract/            DTOs, ApiError, permission names, command list; ts-rs export
│  ├─ sl-infra-sqlite/        repositories, unit of work, migrations/, report SQL
│  ├─ sl-infra-print/         ESC/P, ESC/POS, PDF, barcodes, Windows spooler
│  ├─ sl-infra-backup/        online backup, verify, rotation, restore
│  ├─ sl-adapter-tauri/       #[tauri::command] per contract command
│  ├─ sl-adapter-http/        axum routes per contract command (LAN / dev)
│  ├─ sl-server/              binary: http adapter + core (LAN server, dev backend)
│  └─ sl-cli/                 binary: import (F22), backup/restore, integrity check, seed
├─ src-tauri/                 Tauri binary: wiring, config, capabilities, icons
├─ ui/                        Svelte 5 + Vite app
│  ├─ src/lib/api/generated/  ts-rs output (never edited by hand)
│  ├─ src/lib/api/            Transport interface, TauriTransport, HttpTransport, MockTransport, clients
│  ├─ src/lib/components/     LookupField, LineGrid, MoneyInput, DateInput, Confirm, WarningBanner, ApprovalDialog
│  ├─ src/lib/keyboard/       shortcut manager, key legend
│  ├─ src/lib/i18n/           en.json + t() helper
│  └─ src/screens/<feature>/  one folder per feature (F01…F22)
├─ xtask/                     cargo xtask: codegen, check-deps, ci, release
├─ docs/                      requirements and plans
└─ legacy/                    old system and data (read-only, not committed)
```

Crate names use the `sl-` prefix (Storeline). Rust module paths use `sl_…`.

## 3. Rust backend

### 3.1 Crates and dependencies

| Crate | Main dependencies |
|---|---|
| `sl-domain` | `thiserror`, `time`, `rust_decimal` (FIFO intermediates only) |
| `sl-app` | `sl-domain`, `sl-contract`, `tracing` |
| `sl-contract` | `serde`, `ts-rs`, `uuid` |
| `sl-infra-sqlite` | `rusqlite` (features `bundled`, `backup`), `rusqlite_migration`, `sl-app` |
| `sl-infra-print` | `barcoders`, `windows` (Win32 Print Spooler, Windows only), PDF engine from spike S3 |
| `sl-infra-backup` | `rusqlite` backup API, `sha2` for verification hashes |
| `sl-adapter-tauri` | `tauri`, `sl-app`, `sl-contract` |
| `sl-adapter-http` | `axum`, `tokio`, `tower-http`, `sl-app`, `sl-contract` |
| `sl-cli` | `clap`, `anyhow`, infra crates |
| `xtask` | `anyhow`, `cargo_metadata` |

The dependency direction (`adapter → app → domain`, infra implements app ports) is checked by `cargo xtask check-deps`, which reads `cargo metadata` and fails on any forbidden edge. `sl-domain` must not depend on `tauri`, `rusqlite`, `axum` or `tokio` (NFR-MNT-001).

### 3.2 Database access

- One **writer** connection behind a mutex, used for every posting transaction; a small pool of **read-only** connections for search and reports. WAL mode lets reads run while a sale posts.
- Pragmas at open: `journal_mode=WAL`, `foreign_keys=ON`, `synchronous=FULL`, `busy_timeout=5000`.
- `UnitOfWork` wraps `rusqlite::Transaction` (`BEGIN IMMEDIATE`). Services receive repositories bound to that transaction, so stock, sub-ledgers, GL, number series and audit commit together (AP-2).
- Migrations: `crates/sl-infra-sqlite/migrations/NNNN_<name>.sql`, embedded with `include_str!`, applied in order at start-up. Before any migration runs, `sl-infra-backup` takes a verified backup; a failed migration rolls back and restores (NFR-REL-006).
- FTS5 index `items_fts` for item search (NFR-PER-001). Spike S1 confirms FTS5 is present in the bundled SQLite build.
- Why not `sqlx`: the core is synchronous, the posting path needs one explicit transaction, and the backup API is in `rusqlite`. No async runtime is needed outside the HTTP adapter.

### 3.3 Value types

| Type | Inner | Notes |
|---|---|---|
| `Money` | `i64` cents | Checked add/sub; `round_half_up` helpers; `Display` as `Rs 1,234.50` only in print/UI layers |
| `Qty` | `i64` thousandths | |
| `Pct` | `i32` basis points | |
| `DateYmd` | `time::Date` | Business date |
| `Timestamp` | `time::OffsetDateTime` (UTC) | Displayed at +05:30 |
| `DocNo` | `String` | Allocated by `NumberSeries` inside the posting transaction |
| Ids | newtype per table (`ItemId(i64)`, …) | |

In `sl-contract`, every `i64` is exported to TypeScript as `number` (`#[ts(type = "number")]`). Cent values stay far below 2^53, so this is exact.

### 3.4 Commands and the contract

- `sl-contract` holds one request/response pair per command and a single `COMMANDS` list (`sales_invoice_create`, `items_search`, …).
- Both adapters are generated from that list by a `macro_rules!` macro, so a command exists in Tauri and HTTP or in neither.
- `cargo xtask codegen` writes TypeScript types to `ui/src/lib/api/generated/` and a typed client (`api.sales.invoiceCreate(req)`). CI fails if the generated files differ from what is committed.
- `ApiError { code, message, details }`; warnings flow via `*_validate` + `acknowledged_warnings` (architecture §4).
- Every create command takes `client_request_id` (UUID v7, generated in the UI) for idempotency.

## 4. Tauri 2 shell

| Item | Plan |
|---|---|
| Plugins | `single-instance` (registered first; one app per PC), `dialog` (file pickers for import, backup folder, exports), `window-state`, `opener` (open a PDF or folder), `updater` (built in, off by default, NFR-MNT-003) |
| Not used | `fs`, `shell`, `sql`, `http` plugins. The UI never touches files, SQL or the shell directly; Rust does (SEC-013) |
| Capabilities | Minimal: core window/event permissions plus the plugins above. App commands are allowed explicitly |
| CSP | `default-src 'self'`; no remote content; no `unsafe-eval` |
| State | `AppState { services, sessions, config }` managed by Tauri; commands take `State<AppState>` + session token |
| Data folder | `%ProgramData%\Storeline\` (`data\`, `backups\`, `logs\`, `archive\`, `config.toml`) |
| Installer | NSIS, per-machine, WebView2 offline installer embedded, Start-menu shortcut; code signing when a certificate is available |

## 5. Frontend

| Topic | Plan |
|---|---|
| App type | Plain Svelte 5 SPA built by Vite (no SvelteKit; no server rendering is needed inside Tauri) |
| Routing | Small in-app tab/screen router: screens open as tabs (ui-guidelines §1); no URL routing needed |
| State | Runes (`$state`, `$derived`) per screen; shared stores for session, permissions, settings, open tabs and drafts |
| Transport | `Transport` interface; `TauriTransport` (`invoke` from `@tauri-apps/api/core`), `HttpTransport` (`fetch`), `MockTransport` (tests). Chosen at start-up |
| Components | Built in-house: LookupField, LineGrid (virtualised, keyboard), MoneyInput, QtyInput, DateInput, Confirm, WarningBanner, ApprovalDialog, ReportViewer. No large UI kit |
| Styling | Plain CSS with design tokens (CSS custom properties), light and dark themes, tabular figures |
| Keyboard | Central shortcut manager with scopes (global, screen, grid, dialog); the status bar shows the active legend |
| Money in UI | Integers (cents) end to end; formatting and parsing helpers only; the backend returns authoritative totals |
| i18n | `en.json` message catalogue + `t(key, params)`; no hard-coded UI text (NFR-USA-006) |
| Bundle budget | < 500 KB gzip excluding fonts; checked in CI |

## 6. Printing

| Output | Approach |
|---|---|
| Dot-matrix (invoices, tag sheets) | Text layout in Rust, ESC/P control codes, sent RAW through the Windows spooler (`OpenPrinterW` / `StartDocPrinterW` / `WritePrinter`) |
| Thermal 80 mm (receipts, labels) | ESC/POS byte writer (text, cut, barcode commands), sent RAW the same way |
| A4 / A5 (statements, reports, quotations) | PDF rendered in Rust, then printed through the OS or saved. Engine chosen by spike S3 |
| Barcodes | `barcoders` (EAN-13, Code 128) for PDF/label images; native ESC/POS barcode commands for thermal |
| Tests | Golden files with `insta`: rendered text and escape sequences compared with approved samples |

## 7. Security implementation

| Requirement | Implementation |
|---|---|
| SEC-002 | `argon2` Argon2id with per-user salt |
| SEC-005 | Session tokens: 32 random bytes, held in memory, idle timeout per role |
| SEC-006 | Permission check at the start of every `sl-app` service method; adapters never decide |
| SEC-008 | `AuditSink` port, written inside the same transaction as the action |
| SEC-011 | Optional, later: SQLCipher build of SQLite (decision when needed) |
| SEC-012 | LAN mode: `axum` behind `rustls`, self-signed certificate pinned by clients, bind to LAN interface only |
| SEC-014 | `tracing` fields for customer data are kept out of `info` level; reviewed in code review |

## 8. Testing

| Level | Tool | Rule |
|---|---|---|
| Domain | `cargo nextest`, `rstest`, `proptest` | Test names carry the rule id, e.g. `f05_br_003_fifo_consumes_oldest_layer_first` |
| Services | In-memory SQLite + real migrations | Each use case, including rollback on failure and idempotent retry |
| Integrity | `sl-cli check` + test helper | IC-1…IC-8 asserted after every service test that posts |
| Contract | `cargo xtask codegen --check` + `svelte-check` | Generated TS compiles; command list matches both adapters |
| UI components | Vitest + Testing Library + MockTransport | Keyboard behaviour of LookupField, LineGrid, inputs |
| End-to-end | Playwright against `sl-server` + Vite dev server | Invoice and GRN keyboard flows |
| Import | `sl-cli import --dry-run` on `legacy/raw-data` | Reconciliation counts match the expected report |
| Prints | `insta` snapshots | Every built-in template |

## 9. Local tooling, CI and release

- `cargo xtask ci` runs, in order: `fmt --check`, `clippy -D warnings`, `check-deps`, `check-migrations`, `seed-export --check`, `codegen --check`, `nextest`, `cargo deny check` (skipped with a notice when `cargo-deny` is missing), then `pnpm -C ui` `lint`, `check`, `test`, `build` + bundle budget (skipped with a notice when `ui/node_modules` is missing).
- GitHub CI (`.github/workflows/ci.yml`, on pull requests and, through `release.yml`, on `main`; plus `cargo test -p sl-server --features embed-ui` on Linux so the embedded UI is tested): a `rust` matrix on `ubuntu-latest` and `windows-latest` (NFR-POR-002), a `ui` job, and a `perf` job (`nfr_per_001` in release mode). nextest uses the `ci` profile from `.config/nextest.toml` (no retries, JUnit report). Third-party actions are pinned by commit SHA.
- Release (`.github/workflows/release.yml`, on `main`, on tags `vX.Y.Z` and manually): runs CI, builds the UI, builds `sl-server` (feature `embed-ui`) and `sl-cli` in release mode on both OSes, and packages `storeline-<version>-x86_64-unknown-linux-gnu.tar.gz` and `storeline-<version>-x86_64-pc-windows-msvc.zip` (binaries, `README-run.txt`, `LICENSE`). A publish job adds `SHA256SUMS` and creates the GitHub release. The prototype UI is built with `VITE_TRANSPORT=mock` until its screens move onto the server database.
- Versioning: the single source is `[workspace.package] version`. A push to `main` publishes a pre-release `v<version>-main.<run_number>` (the newest 10 are kept); a manual tag `v<version>` publishes a full release and must match `Cargo.toml`. `sl-server --version` prints `<version>+<git short sha>`. Rules and branch protection: [CONTRIBUTING.md](../../CONTRIBUTING.md).
- `cargo xtask release` builds and packages the same archives for the current OS into `target/release-artifacts/` with `SHA256SUMS` (`--dry-run` prints the steps).
- Windows installer: `cargo xtask release` will later call `tauri build` to produce the signed NSIS installer (backend plan slice 8); it is not part of the archive release yet.

## 10. Spikes (do first, one or two days each)

| # | Question | Done when |
|---|---|---|
| S1 | Bundled SQLite has FTS5; search meets NFR-PER-001 on 20,000 items imported from `legacy/extracted/buddhika.db` | Benchmark result recorded here |
| S2 | Raw printing to the shop's dot-matrix and an 80 mm thermal printer through the Windows spooler | One invoice prints correctly on each |
| S3 | A4/A5 PDF engine: compare an embedded Typst renderer, `printpdf`, and printing HTML from a hidden webview | Engine chosen; quotation sample renders |
| S4 | `ts-rs` export of contract types (enums as string unions, `i64` as `number`) and the command macro for both adapters | Generated client compiles; one command works over Tauri and HTTP |
| S5 | Cold start ≤ 3 s and invoice post ≤ 300 ms on a reference-class PC | Timings recorded here |

**S4 result (slice 6):** the HTTP half is complete — every contract command is `POST /api/<command>` generated from `for_each_command!`, `GET /api/version` returns `{ app_version, schema_version, contract_hash }`, and the generated TS client is the interface description. The Tauri half is the slice-8 placeholder (`sl-adapter-tauri` holds the handler-name check but no `tauri` dependency).

## 11. Decisions log

| Date | Decision |
|---|---|
| 2026-12-12 | Product renamed Storeline; crate prefix `sl-` kept |
| 2026-12-12 | `rusqlite` over `sqlx`; `ts-rs` over `tauri-specta` (contract must serve the HTTP adapter too); plain Svelte SPA over SvelteKit; `time` over `chrono` |
