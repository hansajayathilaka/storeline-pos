---
name: db-migration
description: Make a Storeline SQLite schema change - new numbered migration file, column type conventions, constraints, indexes, FTS, and keeping the data-model doc in step. Use for any new table, column, index or data fix.
---

# Schema migration

## Rules
- New file only: `crates/sl-infra-sqlite/migrations/NNNN_<short_name>.sql` (next number, 4 digits). Never edit a migration that has been released or merged.
- Migrations run at start-up after an automatic verified backup; a failure rolls back the transaction and restores. Keep each migration a single transaction-safe script.
- Data must survive: to change a column, create the new table, copy, drop, rename (SQLite style) — and keep FKs valid (`PRAGMA foreign_key_check` in the test).

## Column conventions (data-conventions §1, §5)
| Concept | SQL |
|---|---|
| Id | `id INTEGER PRIMARY KEY` |
| Money | `INTEGER NOT NULL` cents (`_cents` suffix not needed; the type is the convention) |
| Qty | `INTEGER` thousandths |
| Percent | `INTEGER` basis points |
| Business date | `TEXT` `YYYY-MM-DD` with `CHECK (date(x) IS x)` |
| Timestamp | `TEXT` ISO-8601 UTC |
| Boolean | `INTEGER NOT NULL CHECK (x IN (0,1))` |
| Enum | `TEXT NOT NULL CHECK (x IN ('DRAFT','POSTED','VOID'))` |
| Business code | `TEXT NOT NULL UNIQUE COLLATE NOCASE`, stored upper-case |

Masters add `created_at, created_by, updated_at, updated_by, row_version, is_active`. Posted documents add `status, business_date, posted_at, posted_by, printed_count, client_request_id UNIQUE`.

## Also
- Foreign keys for every reference; indexes on every FK used in queries and on report filters (date ranges, party, item).
- Item search: keep `items_fts` (FTS5) in sync with triggers or in the same repository write.
- Append-only tables (`stock_movements`, `journal_entries`, `journal_lines`, posted documents): add `BEFORE UPDATE`/`BEFORE DELETE` triggers that `RAISE(ABORT, ...)` where the spec allows no change.
- Update `docs/02-architecture/data-model-overview.md` and the feature spec's "Data" section in the same change.
- Test: run all migrations on an empty in-memory DB and on a DB at the previous version with sample data.
