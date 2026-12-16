# Delivery Roadmap

Build order for v1. Each milestone ends with working, tested software. A feature counts as done only when its acceptance criteria (`Fnn-AC-nnn`) pass as automated tests and the integrity checks (IC-1…IC-8) hold after every test that posts.

## Milestones

| # | Milestone | Features | Exit criteria |
|---|---|---|---|
| M0 | **Foundations** | Spikes S1–S5, workspace, `xtask`, CI, contract + codegen, transports, SQLite + migrations, app shell (tabs, menu, shortcut manager, status bar) | `cargo xtask ci` green; one sample command works over Tauri and HTTP |
| M1 | **Platform** | F01 users/auth/roles, F02 company & settings, F21 audit trail, F20 backup (automatic, verified, rotated) | Owner first-run, login, permissions enforced in services, backup + test restore from UI |
| M2 | **Masters & ledger core** | F03 reference lists, F04 item catalogue + search, F16 chart of accounts + journal + posting engine, F10/F12/F15 master records (customers, suppliers, mechanics) | Item search ≤ 100 ms on 20,000 items; a manual journal posts and balances |
| M3 | **Stock in** | F05 inventory ledger + FIFO + stock count + adjustments, F13 GRN + pricing + purchase returns, F12 payables, F14 price tags & labels | GRN updates stock, FIFO layers, supplier balance and GL in one transaction; labels print |
| M4 | **Selling** | F06 counter sales, F07 sales returns, F08 quotations & proforma, F09 insurance bills, F19 printing & templates | 5-line cash invoice ≤ 30 s by keyboard; invoice posts ≤ 300 ms; prints on dot-matrix, thermal, A4/A5 |
| M5 | **Money** | F10 receivables (receipts, allocation, statements, ageing), F11 cheques, F15 commission, F16 cash & bank + financial statements, F17 tax (built, off) | Trial balance balances; control accounts equal sub-ledgers (IC-3, IC-4, IC-6, IC-7) |
| M6 | **Reports & go-live** | F18 reports & dashboard, F22 data import, parallel run, cut-over | Import reconciliation matches; owner signs off a parallel-run week; old system archived read-only |

**Note (M6 status, F22 import):** `sl-cli import` is set up for a **clean go-live**: by default it loads masters only (items with fitments, categories, makes, brands and models, customers, suppliers including the legacy supplier list, mechanics) into a new database. Open customer items, pending cheques and supplier balances are not imported unless `--include-opening` is given; they are listed with their totals. Duplicate item codes are removed and listed; other gaps are imported with a placeholder or blank and listed. Every gap goes to a missing-pieces CSV beside the reconciliation report; the source is read-only and hash-checked. Built on the decoded legacy database, not the raw `.DAT` files; the archive, opening stock and opening journal are still manual steps, and this build has no screen to enter opening balances by hand. See [production-seeding.md](production-seeding.md).

**Note (M5 status, slice 16):** F15 mechanics and commission are built: schemes (flat, by category or make, fixed per item; tiered refused until built), mechanic records and card, bulk reassignment, commission accrued at invoice posting and reversed by returns and voids, payable tracking, `CP-` payment vouchers (cash, bank transfer, cheque), statements and summary, and IC-7. Set-off, tiered schemes, payment reversal and the screens are not built. See [F15 §10](../03-features/F15-mechanics-commission/README.md).

**Note (M3/M4 status, slice 15):** F19 printing and document layouts are built on one pipeline: templates (versioned, built-in per printer kind), print preview, copies and COPY reprints, a print log with OK and FAILED rows, and printer profiles and mapping. F14 label jobs can start from a posted GRN. The Windows RAW spooler (spike S2), the A4/A5 PDF engine (spike S3), the template editor screen, and label jobs from stock counts or price changes are not built. See [F19 §9](../03-features/F19-printing-documents/README.md) and [F14 §9](../03-features/F14-price-tags-labels/README.md).

**Note (M4 status, slice 14):** F11 cheque lifecycle and F12 supplier payables core are built: cheque deposit, clear, return, redeposit, close and issued-cheque cancel; supplier payments with allocation, reversal and printing, the AP ledger, ageing and balances, supplier bills, and credit and debit notes. Screens, bank reconciliation and the F11 creation events are not built. See [F11 §11](../03-features/F11-cheques/README.md) and [F12 §10](../03-features/F12-suppliers-payables/README.md).

**Note (M4 status, slice 13):** F07 sales returns and the F10 receivables core are built: returns from an invoice or without one, receipts with auto-allocation and advances, reversal, apply credits, the ledger, statements and ageing. Customer notes, cheques (F11) and the screens are not built. See [F07 §10](../03-features/F07-sales-returns/README.md) and [F10 §10](../03-features/F10-customers-receivables/README.md).

**Note (M4 status):** F06 counter sales core is built (slice 12): drafts, validate, post, void, reprint, day summary and search, with the stock, receivable and GL posting. F07, F08, F09 and F19 full layouts, and the F06 cash-up, are not built. See [F06 §10](../03-features/F06-sales-invoicing/README.md).

**Note (UI wiring, slice 1):** the web archive and the desktop app now call the real backend through the bridge (`ui/src/lib/api/bridge/`); the mock is dev-only. The areas wired and the ones still on the mock path are listed in [dev-environment.md](dev-environment.md) (Production transport). **Note (UI wiring, slice 2):** stock (on hand, history, valuation) and GRN purchasing (draft, validate, post, get, search, print) now go through the bridge; see [dev-environment.md](dev-environment.md). **Note (UI wiring, slice 3):** counter sales (F06), sales returns (F07), receipts and receivables (F10) and cheques (F11: the register and clear) now go through the bridge; see [dev-environment.md](dev-environment.md). **Note (UI wiring, slice 4):** the payables ledger and the supplier card's payables (F12), label templates, preview and print (F14), and the printer set-up, templates and print preview (F19) now go through the bridge; see [dev-environment.md](dev-environment.md). **Note (UI wiring, slice 5):** the F18 reports (daily sales summary, invoice register, stock valuation, receivables ageing: run, export and print) and the owner dashboard now go through the bridge; see [dev-environment.md](dev-environment.md). **Note (UI wiring, slice 6):** quotations (F08: new draft, validate, save, list, get and convert to an invoice draft) now go through the bridge, and the F08 and F09 backend (including the insurance claim bill, F09) is built; see [dev-environment.md](dev-environment.md) and the F08 and F09 specs. Cheque deposit and return, the day summary, cash-up, the other catalogue reports, the insurance claim bill screen, backup, stock counts and adjustments are the next UI wiring work.

**Note (M0 status):** the backend is built over HTTP first (`sl-server` with the UI embedded; CI and release pipelines for Linux and Windows are in place). Slice 8 adds the Tauri shell (`storeline-desktop`), the Tauri command layer (`sl-adapter-tauri`, one command per contract command) and `TauriTransport`, so `app_status` runs over Tauri and HTTP. The Linux side is verified for the shell's logic, the IPC path, the headless start with `app_status` over the webview, and the single instance. What is still unverified (the Windows installer and its permissions, the Windows single instance, the `.deb` and NSIS builds, the GitHub gating) is listed in [dev-environment.md](dev-environment.md) §6. M0 is signed off after the first GitHub run of the `desktop` jobs and a Windows install of the NSIS installer; both are pending until the change is pushed.

## Go-live checklist (F22)

1. Run `sl-cli import --dry-run --report <file>` on a fresh copy of the shop's live data folder; review the report and its missing-pieces CSV with the owner.
2. Physical stock count; enter opening stock through a stock count document (D5).
3. Import masters (clean go-live, the default: no balances, no history). Work through the missing-pieces CSV; decide with the owner how each customer balance, pending cheque and supplier balance is carried forward (confirm supplier balances with each supplier, D4). Use `--include-opening` only if the owner wants open customer items and pending cheques imported.
4. Parallel run: old and new systems side by side, daily comparison of sales totals and cash.
5. Cut-over: final import of masters (`--final`), old data folder archived under `%ProgramData%\Storeline\archive\`. See [production-seeding.md](production-seeding.md) for commands.

## Open questions

| # | Question | Raised |
|---|---|---|
| Q1 | Make vehicle-specific features (vehicle brands/models, fitments, vehicle no. on invoices, insurance bills, mechanic commission, vehicle-type letter in item codes) an optional "automotive" module, so Storeline suits other kinds of shops? | 2026-12-12 |
| Q2 | Exchange return: the return value is applied only to a new invoice on account. Should a cash invoice also take the exchange value as a tender (cash, cheque, or card reference), or keep it on account? | 2026-12-16 |
| Q3 | Customer notes CN-/DN-: schedule in the next slice, or defer to the F10 screens slice? | 2026-12-16 |
