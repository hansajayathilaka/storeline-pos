# Architecture

## 1. Principles

| # | Principle | Consequence |
|---|---|---|
| AP-1 | **Core knows nothing about Tauri.** | Business logic lives in plain Rust crates. Tauri is one adapter; an HTTP adapter can serve the same core (LAN mode, tests, scripts). |
| AP-2 | **One business event = one DB transaction.** | Invoice, GRN, receipt, payment etc. commit stock, sub-ledgers and GL together or not at all. |
| AP-3 | **Append-only history.** | Posted documents, stock movements and ledger entries are never updated or deleted; corrections are new reversing documents. |
| AP-4 | **Derived values are derived.** | On-hand, balances, open amounts are computed from ledgers; cached columns are updated in the same transaction and verifiable by a check job. |
| AP-5 | **Typed contract.** | Request/response DTOs are defined once in Rust and exported to TypeScript (code generation), so UI and backend cannot drift. |
| AP-6 | **UI talks to a transport interface, not to Tauri.** | Svelte code calls `api.sales.createInvoice(dto)`; the transport is Tauri IPC in desktop mode, HTTP in LAN/dev mode, a mock in UI tests. |
| AP-7 | **Offline first.** | Everything runs locally; no internet needed. |

## 2. Context

```
 ┌──────────────────────────── Tauri desktop app ────────────────────────────┐
 │  Svelte 5 + Vite UI (webview)                                              │
 │    └─ api client  ──► Transport (TauriTransport | HttpTransport | Mock)    │
 │                              │ invoke("cmd", dto)                          │
 │  adapter-tauri (thin)  ◄─────┘                                              │
 │    └─ calls app services ──► core-app ──► core-domain                       │
 │                                 │                                           │
 │                                 └─► ports ──► infra-sqlite / infra-print /  │
 │                                               infra-backup / infra-clock    │
 └─────────────────────────────────────────────────────────────────────────────┘
          printers (ESC/P dot-matrix, ESC/POS thermal, OS spooler / PDF)
          SQLite file  %ProgramData%\Storeline\data\shop.db  (+ WAL)
          backups      %ProgramData%\Storeline\backups\  + optional USB/cloud folder
```

## 3. Rust workspace (crates)

| Crate | Responsibility | May depend on |
|---|---|---|
| `sl-domain` | Entities, value objects (`Money`, `Qty`, `DocNo`, `DateYmd`), invariants, pure rules: pricing, rounding, discount, FIFO allocation, ageing, commission, GL posting templates. **No I/O, no async, no serde-to-DB.** | `rust_decimal`, `chrono`/`time`, `thiserror` |
| `sl-app` | Use-case services (`SalesService::create_invoice`, `GrnService::post`, …). Orchestrates domain + ports inside a unit of work. Authorisation checks. Emits domain events. | `sl-domain`, `sl-contract` |
| `sl-contract` | DTOs (request/response), error codes, permission names. `serde` + TypeScript export (e.g. `ts-rs` or `specta`). Versioned. | `serde` |
| `sl-infra-sqlite` | Repositories implementing ports, migrations, unit-of-work (transaction), query/report SQL. | `rusqlite` or `sqlx` (SQLite), `sl-app` ports |
| `sl-infra-print` | Renderers: dot-matrix text (ESC/P), thermal (ESC/POS), HTML→PDF/OS print for A4/A5, barcode generation. | printing libs |
| `sl-infra-backup` | Online SQLite backup, rotation, verify, restore. | `rusqlite` backup API |
| `sl-adapter-tauri` | `#[tauri::command]` functions, one per contract command; maps errors; holds `AppState` (service container, session). No business logic. | `tauri`, `sl-app`, `sl-contract` |
| `sl-adapter-http` | Optional `axum` server exposing the same commands as `POST /api/<command>` with token auth (LAN mode). | `axum`, `sl-app` |
| `sl-cli` | Admin CLI: data import (F22), backup/restore, integrity check, seed data. | `sl-app`, infra crates |
| `src-tauri` | The Tauri binary: wires adapter-tauri + infra, config, window, plugins. | all |

Dependency rule: arrows only point inward (`adapter → app → domain`). Enforced with `cargo deny`/workspace lints or a simple CI script.

## 4. Command (API) design

- One command per use case: `sales_invoice_create`, `sales_invoice_get`, `items_search`, …. Names are listed in the "Backend commands" section of each feature spec.
- Signature: `fn(session: SessionToken, req: XxxRequest) -> Result<XxxResponse, ApiError>`.
- `ApiError { code: "STOCK_NEGATIVE_WARNING" | "VALIDATION" | "FORBIDDEN" | "CONFLICT" | "NOT_FOUND" | "PERIOD_CLOSED" | …, message, details }`.
- **Warnings vs errors**: rules such as negative stock (D6) and credit limit (D7) return `warnings[]` from a `*_validate` call; the UI shows them and re-submits with `acknowledged_warnings: [...]`. The service re-checks on submit.
- **Idempotency**: create commands accept `client_request_id` (UUID); a repeated id returns the first result (protects against double-click / retry double invoices).
- **Concurrency**: masters carry `row_version`; updates with a stale version return `CONFLICT`.
- Reads for big lists are paged (`cursor`, `limit`) and searchable server-side.

## 5. Frontend (Svelte 5 + Vite + TypeScript)

| Topic | Rule |
|---|---|
| Structure | `ui/src/lib/api/` (generated types + `Transport` interface + clients), `ui/src/lib/components/` (grid, lookup, money input, date input, dialog, shortcut bar), `ui/src/routes|screens/` per feature |
| Transport | `interface Transport { call<Req, Res>(cmd: string, req: Req): Promise<Res> }`. `TauriTransport` uses `invoke` from `@tauri-apps/api/core`; `HttpTransport` uses `fetch`. Chosen at start-up from config. |
| State | Svelte stores/runes per screen; session store (user, permissions, settings). No business rules in UI except input formatting; totals shown in UI are recomputed and returned by backend on save. |
| Keyboard | Central shortcut manager (see ui-guidelines.md). |
| Printing | UI requests `print_document(doc_type, id, printer_profile)`; rendering and sending happen in Rust. |
| Size target | Production bundle < 600 KB gz excluding fonts (JS, CSS and HTML of every chunk, lazy chunks included; `ui/scripts/check-budget.mjs`). Raised from 575 KB, on the owner's decision, for the F03 reference list screens and item attributes: the id-based item contract, the list commands and the Makes, Categories and Vehicles screens took the build from 569.6 KB to 578.9 KB (about 9 KB gz), and the vehicle multi-select on the item form follows. Raised from 570 KB in the F01 first-run Owner set-up slice: the set-up form, the one-time recovery code panel, their strings, the bridge mapping and the prototype handlers took the build from 566.4 KB to 569.6 KB (about 3.2 KB gz). A fresh install cannot sign in without the set-up screen, so it is not cut. Raised from 562 KB in the F22 master data import slice: the import screen (file check, preview, confirm, result report), its logic and strings and the bridge mapping took the build from about 557 KB to 566.4 KB (about 4.4 KB gz). Raised from 536 KB in the F16 manual vouchers and F17 tax slice: the payment, receipt, transfer and general journal screens, the tax settings, codes and reports screens, their logic and their strings took the build from 533.8 KB to 557.5 KB (about 24 KB gz: the five screens about 18 KB, the logic about 2 KB, the strings about 2 KB). The screens are lazy-loaded, but the budget counts every chunk, so splitting does not lower the number. Raised from 528 KB in the ledger and tax completion slice: the recurring voucher screen (F16-FR-024) with its F9 voucher print preview, the report paging controls and the turnover levy catalogue entries took the build from 528 KB to 533.8 KB. Lazy-loading the recurring screen does not lower the number, since the budget counts every chunk. Raised from 524 KB in the F19 printing slice: the document template editor, the print log panel, the PDF preview and their strings took the build from 524.0 KB to 526.0 KB. Raised from 520 KB in the F14 completion slice: the template editor, the decode dialog, the four label sources and their strings took the build from 513.7 KB to 520.6 KB (about 6.9 KB gz). The screens are not split out: the budget counts every chunk, so splitting would not lower it. Raised from 500 KB in slice 17: the F16 periods and year-end screen, its strings and the cash and bank dashboard tile took the build from 495.5 KB to about 502 KB, and the screen is already lazy-loaded, so a further cut would mean removing shipped behaviour. Raised from 510 KB in the F10/F12 notes slice: the customer and supplier note dialogs, the write-off dialog, the card balance screens and their strings took the build to 513.8 KB. The budget counts every chunk, lazy ones included, so code-splitting does not lower the number. Revisit when the budget is next exceeded. |

## 6. Deployment modes

| Mode | Description | When |
|---|---|---|
| **Embedded (default)** | Tauri app hosts core + SQLite in-process. Single PC. | v1 (decision D1) |
| **LAN server** | One PC runs `sl-server` (adapter-http + core + SQLite) as a Windows service; other PCs run the Tauri app with `HttpTransport` pointing to it. SQLite stays on the server PC only (never on a network share). | Enabled by config if the shop adds a second counter PC |
| Dev/test | `sl-server` + Vite dev server in a browser; or Tauri dev. | Development |

Switching modes needs no code change in UI or core — only configuration.

## 7. Data storage

- SQLite 3, WAL mode, `foreign_keys=ON`, `synchronous=FULL` for the posting path.
- Schema migrations versioned and embedded in the binary; applied at start with automatic pre-migration backup.
- See [data-conventions.md](data-conventions.md) and [data-model-overview.md](data-model-overview.md).

## 8. Cross-cutting services (ports)

| Port | Purpose |
|---|---|
| `Clock` | Business date/time (testable; business date may differ from wall clock after midnight — configurable day cut-off) |
| `NumberSeries` | Gap-free document numbers allocated inside the posting transaction |
| `UnitOfWork` | Transaction boundary |
| `Repositories` | One per aggregate |
| `GlPoster` | Turns domain events into balanced journal entries (F16) |
| `AuditSink` | Writes audit records (F21) |
| `Printer` | Render + send (F19) |
| `BackupService` | F20 |

## 9. Error handling and logging

- No panics across the adapter boundary; all errors mapped to `ApiError`.
- Structured logs (`tracing`) to rolling files in `%ProgramData%\Storeline\logs`, 30 days. No customer personal data at info level.
- Unexpected errors show a dialog with an error id that matches the log line.

## 10. Testing strategy (summary)

| Level | Scope |
|---|---|
| Domain unit tests | Every BR in feature specs has at least one test; property tests for FIFO and allocation |
| Service tests | In-memory SQLite; each use case incl. rollback on failure |
| Contract tests | Generated TS types compile; command list matches |
| UI tests | Component tests with mock transport; keyboard-flow tests for invoice and GRN |
| Import tests | Data import run on a copy of the current shop data; reconciliation report must match expected counts |
| Golden print tests | Rendered text/ESC output compared with approved samples |
