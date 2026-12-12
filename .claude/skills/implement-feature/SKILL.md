---
name: implement-feature
description: Build one Storeline feature (F01-F22) or one slice of it end to end - spec reading, domain rules, migration, service, contract command, adapters, UI screen, tests and doc sync. Use when asked to implement, build or start a feature or a requirement id.
---

# Implement a feature slice

Work in thin vertical slices (one use case at a time, e.g. "create and post a cash invoice"), not layer by layer across the whole feature.

## 1. Understand
1. Read `docs/03-features/Fnn-*/README.md` in full. Note the FR, BR and AC ids for this slice.
2. Read the shared rules it depends on: `docs/02-architecture/data-conventions.md`, the relevant part of `data-model-overview.md`, `security.md` for permissions, `ui-guidelines.md` for keys.
3. Check the roadmap milestone (`docs/04-plan/roadmap.md`): are the features it depends on built? If not, stop and say which.
4. If the spec is silent or ambiguous on something you need, ask. Do not invent business behaviour. Use the `legacy-analyst` agent only for evidence, then confirm with the owner.

## 2. Build, inside out
| Step | Where | Skill |
|---|---|---|
| Value types and pure rules, with tests named by BR id | `crates/sl-domain` | — |
| Tables / indexes | `crates/sl-infra-sqlite/migrations/` | `db-migration` |
| Ports (traits) + service method with permission check and one `UnitOfWork` | `crates/sl-app` | `posting-rules` if it posts |
| Repository implementation | `crates/sl-infra-sqlite` | — |
| Request/response DTOs + command | `crates/sl-contract`, both adapters | `add-command` |
| Screen | `ui/src/screens/<feature>/` | `ui-screen` |
| Print template (if the slice prints) | `crates/sl-infra-print` | — |

## 3. Prove
- Each BR id → domain or service test. Each AC id in the slice → automated test.
- Service tests: in-memory SQLite with real migrations; assert IC-1…IC-8 after posting; test rollback and idempotent retry.
- UI: component test with `MockTransport`; for counter/GRN flows, a Playwright keyboard flow.
- Run `cargo xtask ci` (or at least fmt, clippy, nextest for touched crates, codegen, `pnpm -C ui check test`).

## 4. Close
- If behaviour differs from the spec in any way, update the spec in the same change (use `edit-spec`) or raise it — never leave them out of step.
- Ask the `architecture-reviewer` agent to review the diff.
- Report: ids implemented, ids still open in this feature, test results.
