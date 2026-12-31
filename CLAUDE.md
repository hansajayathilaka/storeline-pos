# Storeline — Claude instructions

Storeline is a keyboard-first desktop POS, inventory and double-entry accounting system for retail and trade shops. The first customer is a motorcycle and three-wheeler spare-parts shop in Sri Lanka that today runs a 1998 QuickBASIC DOS system. Storeline replaces that system.

**Status:** requirements final; features of milestones M0–M6 largely built (backend, UI, desktop shell, CI). Still to do: Windows installer and printer checks on real hardware, and go-live. Open gaps per feature are in the feature specs and [docs/04-plan/roadmap.md](docs/04-plan/roadmap.md).

## Where things are

| Path | What |
|---|---|
| [docs/README.md](docs/README.md) | Index of all requirements |
| `docs/01-overview/` | Scope, product decisions D1–D13, roles, glossary |
| `docs/02-architecture/` | Architecture, data conventions, data model, security, NFRs, UI rules |
| `docs/03-features/Fnn-*/README.md` | One full spec per feature (F01–F22) |
| `docs/04-plan/` | Tech stack, roadmap, dev environment |
| `legacy/` | Old system: original archive, live data files, SQLite/CSV extracts, decoded source, as-built SRS. **Read-only.** See [legacy/README.md](legacy/README.md) |
| `crates/`, `src-tauri/`, `ui/`, `xtask/` | Code (layout in [tech-stack.md](docs/04-plan/tech-stack.md) §2) |

## Stack

Rust (stable, edition 2024) core in `sl-*` crates · Tauri 2 shell · Svelte 5 + Vite + TypeScript UI · SQLite via `rusqlite` · `ts-rs` contract codegen · pnpm. Full detail and reasons: [docs/04-plan/tech-stack.md](docs/04-plan/tech-stack.md).

## Rules that must never break

1. **Core knows nothing about Tauri.** `sl-domain` has no I/O and no dependency on `tauri`, `rusqlite`, `axum` or `tokio`. Dependencies point inward only: `adapter → app → domain`; infra implements app ports. `cargo xtask check-deps` enforces this.
2. **One business event = one DB transaction.** Stock, sub-ledgers, GL, number series and audit commit together or not at all.
3. **Append-only history.** Posted documents, stock movements and journal entries are never updated or deleted. Corrections are new reversing documents.
4. **No floating point for money or quantity.** Money = `i64` cents, qty = `i64` thousandths, percent = `i32` basis points. Rounding per [data-conventions.md](docs/02-architecture/data-conventions.md) §2.
5. **Business rules live in Rust.** Adapters (Tauri, HTTP) and the UI hold no business logic. Permissions are checked in `sl-app` services, never only in the UI.
6. **Typed contract.** DTOs are defined once in `sl-contract`; TS types are generated (`cargo xtask codegen`). Never hand-edit `ui/src/lib/api/generated/`.
7. **UI calls the `Transport` interface**, never `invoke` directly.
8. **Warnings vs errors:** negative stock and credit limit are warnings (`*_validate` → `acknowledged_warnings`), not errors.
9. **Idempotency:** every create command takes `client_request_id`.
10. **Keyboard first:** every function works without a mouse; shortcuts per [ui-guidelines.md](docs/02-architecture/ui-guidelines.md).
11. **Integrity checks IC-1…IC-8** ([data-model-overview.md](docs/02-architecture/data-model-overview.md)) must hold after every posting test.

## Owner decisions

Product decisions D1–D13 in [vision-and-scope.md](docs/01-overview/vision-and-scope.md) §4 were confirmed by the owner. Do not change them, or anything that contradicts them, without asking. Key ones: single PC first with optional LAN mode; full double-entry GL; FIFO costing; tax engine built but off; negative stock and credit limit warn only; migrate masters + open balances only, opening stock from a physical count; group discounts off, mechanic commission on.

The owner is not an expert in the old system. When a business meaning is unclear, ask; do not guess from old code alone.

## Writing requirements docs

- Use the edit-spec skill. Modern POS terms; no legacy field names, old file names or old SRS ids outside the F22 import mapping; no `[OPEN]` markers or gap files.
- IDs: `Fnn-FR-nnn`, `Fnn-BR-nnn`, `Fnn-AC-nnn`, `NFR-xxx-nnn`, `SEC-nnn`. Never renumber an existing id; add new ones at the end.
- Priority MoSCoW (M/S/C/W). Settings are referenced as "setting `x.y`" from the F02 catalogue.
- When code changes behaviour, update the spec in the same change.

## Writing code

- Test names carry the rule id: `f05_br_003_fifo_consumes_oldest_layer_first`.
- Command names: `<area>_<entity>_<action>` in snake_case (`sales_invoice_create`).
- Migrations: new numbered SQL file only; never edit an applied migration.
- Errors: `thiserror` in libraries, `anyhow` only in `sl-cli` and `xtask`. No `unwrap()`/`expect()` outside tests and start-up wiring.
- Commit messages and PR titles: Conventional Commits `<type>(<scope>): <summary>`; types and version bumps in [CONTRIBUTING.md](CONTRIBUTING.md). Squash merge only.
- All UI text goes through `t()` (`ui/src/lib/i18n/en.json`).
- Before finishing: `cargo xtask ci` (or the narrower commands in [dev-environment.md](docs/04-plan/dev-environment.md)).

## Legacy data and privacy

- Never modify anything under `legacy/`. Copy to `target/` or a temp folder to experiment.
- `legacy/` holds real customer and supplier personal data. It is git-ignored. Never commit it, paste it into issues or docs, or send it to any outside service. Test fixtures must be anonymised.

## Agents and skills

| Agent (`.claude/agents/`) | Use for |
|---|---|
| `spec-keeper` | Answering "what does the spec say", keeping docs consistent, editing specs |
| `legacy-analyst` | Finding out how the old system behaved, from decoded source and data (read-only) |
| `rust-core-engineer` | Domain, services, SQLite infra, adapters |
| `svelte-ui-engineer` | Screens, components, keyboard flows |
| `migration-engineer` | F22 importer in `sl-cli` |
| `test-engineer` | Tests mapped to BR/AC ids, integrity checks, fixtures |
| `architecture-reviewer` | Reviewing a change against the rules above |

| Skill (`.claude/skills/`) | Use for |
|---|---|
| `implement-feature` | A vertical slice of one feature, spec to UI |
| `add-command` | A new backend command across contract, service, adapters and TS client |
| `db-migration` | A schema change |
| `posting-rules` | Any code that posts stock, sub-ledger or GL entries |
| `ui-screen` | A new keyboard-first screen |
| `legacy-lookup` | Querying old data and source |
| `edit-spec` | Changing requirements docs |
