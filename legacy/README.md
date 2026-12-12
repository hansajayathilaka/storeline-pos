# Legacy system

The shop's current system: a QuickBASIC 4.5 DOS suite ("1998 Ver 7.02") for stock, billing, debtors, creditors and general ledger. Everything here is **read-only reference material** for the rebuild and the data import (F22).

> **Personal data.** These files contain real customer and supplier names, addresses, phone numbers and balances. This folder is git-ignored except this README. Do not commit, share or upload any of it. Anonymise anything used as a test fixture.

| Path | Content | Size |
|---|---|---|
| `original/Software-original-2026-12-11.zip` | Untouched archive of the whole old installation (1,246 files) taken on 2026-12-11. The master backup: restore from here if anything else is damaged | 20 MB |
| `raw-data/BAJAJ/` | The live program and data folder: fixed-length `.DAT` files, `.NDX` indexes, compiled `.EXE`s, plus the `NOV11` snapshot. This is the input for `sl-cli import` | 109 MB |
| `extracted/buddhika.db` | The main data files decoded into SQLite (stock, sales, GRN, customers, suppliers, outstanding items, cheques, sales reps, categories, vehicle models). Fast to query | 22 MB |
| `extracted/csv/` | The same data as CSV, one file per old data file | 14 MB |
| `extracted/layouts.json` | Record layouts used to decode the `.DAT` files | 1 KB |
| `analysis/REPORT.md` | Short analysis of the old system: folders, modules, data files | |
| `analysis/SRS.md` | Reverse-engineered as-built requirements of the old system, with evidence tags | |
| `source/` | 95 decoded QuickBASIC source modules (`.BAS`) | 2.5 MB |

## How to use it

- Business meaning: start with `analysis/SRS.md`, then the source module it cites. Confirm unclear meanings with the owner.
- Data questions: query `extracted/buddhika.db` with any SQLite client.
- Import development: always work on a copy of `raw-data/BAJAJ` (e.g. under `target/`). The importer opens its source read-only.
- The new system's requirements (`docs/`) are authoritative. The old system is evidence, not a spec.
