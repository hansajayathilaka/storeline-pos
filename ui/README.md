# Storeline UI

Svelte 5 (runes) + Vite + TypeScript strict. This is the Storeline production UI. The web build
(`pnpm build`, the archive) calls the real backend at the same origin (`VITE_TRANSPORT=http`, through the
bridge in `src/lib/api/bridge/`). The desktop build (`pnpm build:tauri`) uses the Tauri transport, also through the
bridge. The in-memory mock is for development only (`pnpm dev`, or `VITE_TRANSPORT=mock`). Which commands are wired
is listed in [docs/04-plan/dev-environment.md](../docs/04-plan/dev-environment.md) (Production transport).
The production build (`.env.production`, `VITE_PROTOTYPE=false`) has no demo tools: no DEMO badge, no demo
accounts on the login form, no demo panel or demo reset. Feedback comments are off until switched on in Settings
(General tab) and can only be sent, not read back (`src/lib/comments/shopRemote.ts`, `firestore.rules`).

## Commands

```sh
pnpm install          # once
pnpm dev              # http://localhost:5173
pnpm check            # svelte-check, TypeScript strict
pnpm lint             # ESLint + Prettier --check   (pnpm format fixes formatting)
pnpm test             # Vitest + Testing Library
pnpm build            # production build + bundle budget (< 524 KB gzip, fonts excluded)
pnpm e2e              # Playwright keyboard flows (first: pnpm exec playwright install chromium)
```

URL switches: `?reset=1` restores the seed, `?probe=1` opens the key-probe page.

## Demo users (shown on the login screen in demo builds only)

| Code    | Name                  | Role        | PIN    |
| ------- | --------------------- | ----------- | ------ |
| `OWNER` | Demo Owner            | Owner       | `1111` |
| `MGR`   | Nimali Fernando       | Manager     | `2222` |
| `CASH`  | Kasun Jayasinghe      | Cashier     | `3333` |
| `STORE` | Ranjith Bandara       | Storekeeper | `4444` |
| `ACC`   | Dilani Wickramasinghe | Accountant  | `5555` |

On the login and lock screens `Alt+1…5` picks a user. Five wrong PINs lock that user for 5 minutes.

## Screens in this slice

| Screen                               | Route id                 | What works                                                                                                                                                              |
| ------------------------------------ | ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Invoice (S05)                        | `sales.invoice.new`      | Header, item lookup and `F3` search, editable line grid, discounts, totals, payment, park, reprint, approval                                                            |
| Item search (S07)                    | modal                    | Live search, category/make/vehicle/in-stock filters, barcode Enter, equivalents                                                                                         |
| Customer search + quick create (S08) | modal                    | Code/name/phone search, walk-in, `Ins` quick create                                                                                                                     |
| Payment (S06)                        | modal                    | Cash, cheque, card, on account, change, warnings, `Ctrl+Enter` acknowledgement                                                                                          |
| Approval (S09)                       | modal                    | Approver code + PIN + reason, single-use token, price-below-floor path                                                                                                  |
| Print preview (S10)                  | modal                    | Dot-matrix 100 col and thermal 42 col, COPY n, DEMO watermark (demo builds)                                                                                             |
| Parked drafts (S11)                  | `sales.drafts`           | Own drafts (managers see all), `Enter` resumes, survives reload and quick switch                                                                                        |
| Invoice list / search (S12)          | `sales.invoices`         | Number/customer/date/amount/status filters, keyboard list, `Enter` opens, `F8` reprint                                                                                  |
| Invoice view (S13)                   | `sales.invoice.view`     | Read-only header, lines, totals and tenders; `F8` reprint with COPY n; same-day Void with reason (reversal movements)                                                   |
| Daily sales summary (S14)            | `sales.daily_summary`    | Date + user; cash, credit, cheques, card, receipts, expected cash; cashiers see their own day                                                                           |
| Cash-up (S15)                        | `sales.cash_up`          | LKR denomination grid, expected vs counted, difference, supervisor approval when short/over                                                                             |
| Customer list (S18)                  | `customers.list`         | Search, group filter, balance/overdue/on-hold columns, `Ins` create, `Enter` opens the card                                                                             |
| Customer card (S19)                  | `customers.card`         | Profile and edit, credit/available/overdue, open items, ledger with running balance, quick receipt, links to invoices                                                   |
| Item list (S16)                      | `items.list`             | Search, category/make/vehicle/in-stock filters, column chooser, cost column gated, `Ins` create, `Enter` opens the card                                                 |
| Item card/edit (S17)                 | `items.card`             | General, Pricing and Stock tabs editable; fitments, equivalents and barcodes read-only; on-hand, FIFO value, last purchases/sales and price history                     |
| Inventory list (S20)                 | `stock.inventory`        | On-hand, reorder level, low/negative flags, FIFO value gated, filters, `Enter` opens stock history                                                                      |
| Item stock history (S21)             | `stock.history`          | Date range, movements with running balance, cost/value gated, links to the source GRN or invoice                                                                        |
| Supplier list (S22)                  | `suppliers.list`         | Search, terms and balance columns, `Enter` opens the supplier card                                                                                                      |
| Supplier card (S22)                  | `suppliers.card`         | Balance, open AP invoices, ledger with running balance, last GRN and items supplied                                                                                     |
| GRN list (S23)                       | `grn.list`               | Drafts and posted, supplier/date/status filters, `Ins` new, `Enter` opens, `F8` print preview                                                                           |
| GRN entry/view (S24)                 | `grn.new`                | Supplier, invoice no/date, payment type, line grid with price/discount/margin, extra costs, landed cost, totals vs. supplier invoice, validate warnings, post and print |
| Reports index (S25)                  | `reports.index`          | Catalogue grouped by module, permission filtered, unavailable reports greyed, `Enter` opens a viewer                                                                    |
| Report viewer (S26)                  | `reports.view`           | Daily sales, invoice register, stock valuation, receivables ageing; filters, totals, `Enter` drill-down, `F8` print, CSV/XLSX export and saved views                    |
| Company profile (S27)                | `settings.company`       | Edit shop identity, logo placeholder, `F8` previews the newest invoice with the new details                                                                             |
| Settings catalogue (S28)             | `settings.catalogue`     | Module tabs, typed editors (bool/int/pct/enum/text/list), validation, owner-only keys hidden, audited saves                                                             |
| Number series (S29)                  | `settings.number_series` | Prefix, next number, padding and yearly reset; a next number at or below the last used is refused                                                                       |
| Users (S30)                          | `users.list`             | List, create, edit, deactivate and reset PIN; last-owner rule enforced by the backend                                                                                   |
| Roles and permissions (S31)          | `roles.matrix`           | Roles × permissions matrix, arrow keys move, `Space` toggles, `F5` saves changed roles                                                                                  |
| Quotations (S40)                     | `sales.quotations`       | List with status/date/customer/amount filters; editor reuses item/customer lookup and LineGrid; save draft, view and convert to an invoice draft                        |
| Sales returns (S41)                  | `sales.returns`          | List; pick a posted invoice, return quantities with restock/damaged condition, reason and cash/account refund; posts a return, stock-in and AR credit                   |
| Cheques register (S42)               | `cheques.register`       | Seeded received/PDC/deposited/cleared/returned/issued cheques; status/direction/due filters; deposit, clear and return actions                                          |
| Mechanics and commission (S43)       | `mechanics.list`         | Mechanic list with rate, earned and balance; card with attributed sales, commission entries and a period statement                                                      |
| Audit log (S44)                      | `audit.log`              | Date/user/action/entity filters, paging, seeded history plus rows written by the mock's own mutations                                                                   |
| Backup and restore (S45)             | `settings.backup`        | History with verify status, "Back up now" with fake progress and a new verified row; restore shown disabled with the reason                                             |
| Price tags and labels (S46)          | `labels.print`           | Pick a posted GRN and template, preview a label sheet with coded prices and an inline SVG barcode, print                                                                |
| Printers and templates (S47)         | `settings.printers`      | Printer profiles, document→printer mapping and template list; `Enter` previews a sample invoice or GRN                                                                  |

Slices 1–5 are unchanged. The report catalogue also lists F18 reports that are not built yet, greyed out.
The polish pass fixes the collapsed menu rail, the invoice net total, the customer ledger, the invoice
filters, the status-bar legend and the GRN blank-form validation greeting.

## Keys

Global: `Ctrl+K` palette · `F1` help · `F2` new invoice · `F9` calculator · `Ctrl+L` lock / quick switch ·
`Alt+S K P C U M A R T` modules · `Alt+1…9` tab n · `Ctrl+Tab` / `Alt+.` next tab · `Ctrl+B` menu rail ·
`Esc` closes a tab (asks to park a dirty draft) · `Ctrl+Shift+D` demo panel · `Ctrl+Shift+F` feedback.

Invoice: `F3` item search · `F4` customer · `F5` payment · `F6` park · `F8` reprint last · `Alt+M` mechanic ·
`Alt+E` salesperson · `Alt+V` vehicle · `Alt+D` invoice discount · `Alt+N` notes · `Ctrl+Enter` acknowledge.
Line grid: `Enter` right then down · `↑↓` rows · `Ins` add item · `Ctrl+Del` delete row · `Home/End` first/last cell.
Payment: `Alt+1` cash · `Alt+2` cheque · `Alt+3` card · `Alt+4` on account · `F5` post · `Ctrl+Enter` acknowledge · `Esc` back.
Drafts: `↑↓` move · `Enter` resume · `F5` refresh. Lists: typing filters, `Enter` opens.
Invoice list: `↑↓` move · `Enter` open · `F5` search · `F8` reprint · `Alt+F` filters.
Invoice view: `F8` reprint · `Alt+V` void · `Alt+R` return · `F5` reload.
Daily summary: `F5` run · `Alt+U` cash-up. Cash-up: `F5` save · `Alt+R` reload.
Customer list: `↑↓` · `Enter` open · `Ins` new · `F5` refresh. Customer card: `Alt+R` receipt · `Alt+E` edit · `F5` refresh.
Items: `↑↓` move · `Enter` open · `Ins` new · `F5` refresh · `F8` print · `Alt+F` filters. Item card: `F5` save · `Alt+R` reload.
Inventory: `↑↓` · `Enter` stock history · `F5` refresh · `Alt+F` filters. Stock history: `↑↓` · `Enter` opens the source document · `F5` run · `Alt+F` filters.
Suppliers: `↑↓` · `Enter` open · `F5` reload. GRN list: `↑↓` · `Enter` open · `Ins` new · `F8` print · `F5` refresh.
GRN entry: `F3` item · `F4` supplier · `Alt+X` extra costs · `F5` post · `F6` save draft · `F8` print · `Ctrl+Enter` acknowledge warnings.
GRN line grid: `Enter` right then down · `↑↓` rows · `Ins` add item · `Ctrl+Del` delete row.
Reports: `↑↓` · `Enter` opens a report · viewer `↑↓` · `Enter` drill-down · `F5` run · `F8` print · `Alt+E` export CSV · `Alt+F` filters.
Settings: `F5` save · `Alt+R` reload. Roles: `←↑↓→` move · `Space` toggle · `F5` save. Users: `↑↓` · `Enter` edit · `Ins` new · `F5` refresh.
Quotations: `↑↓` · `Enter` open · `F2` new · editor `F3` item · `F4` customer · `F5` save · view `F5` convert · `Esc` back.
Sales returns: `↑↓` · `Enter` open · `F2` pick invoice · editor `F5` post · `Esc` back.
Cheques: `↑↓` · `F5` refresh · `F6` deposit · `F7` clear · `F8` return (reason). Mechanics: `↑↓` · `Enter` card · `F5` refresh · `Esc` back.
Audit: `↑↓` · `PgUp/PgDn` pages · `F5` search · `Alt+F` filters. Backup: `↑↓` · `F5` refresh · `F6` back up now · `F7` verify.
Labels: `F5` reload · `F8` print. Printers: `↑↓` template · `Enter` preview · `F5` reload.

Run the demo in an app window (`msedge --app=http://localhost:5173 --start-fullscreen`); `?probe=1` tells you
which keys the browser lets the page see.

## Firebase Hosting

Hosted web build: **https://storeline-pos.web.app**

```sh
cd ..                      # repo root
pnpm -C ui build
firebase deploy --only hosting --project inventory-management-44d6c
```

The `storeline-pos` Hosting site is configured in `firebase.json`. The default Firebase site for this project is left untouched.

## What is mocked

Everything behind `lib/api/mock/`: authentication (plain-text PINs, no idle timeout), persistence (one
`localStorage` snapshot, key `storeline-proto:v<seed>`), latency (demo panel: instant / normal / 1.5 s),
printer status, 120 items, 25 customers, 15 suppliers, 8 mechanics, 40 posted invoices (`INV-000191`–`INV-000230`,
next `INV-000231`), 3 parked drafts, 15 GRNs (12 posted, 3 drafts), company profile, settings, number series,
backups and the dashboard figures.

Slice 3 adds the receivables mock: `ar_open_items` (one or two opening debit items per customer so
`Σ open = customer balance`), `ar_entries` (ledger with running balance), receipts (`RC-000119` next),
cash-ups and the ageing query. An on-account invoice creates an open item plus a debit; a receipt allocates
oldest due first, any remainder becomes an advance, and both update the customer balance atomically. Void
reverses stock and any receivables debit, refuses an invoice with an allocated receipt, and keeps the number.

Invoice rules live in `lib/api/mock/rules/` (`invoice.ts`, `print.ts`) with tests named after spec ids: line
rounding, invoice discounts, stock-negative and credit warnings, the price floor with a single-use approval token,
idempotent posting and COPY labels. The UI receives computed lines and totals from the mock; it never does pricing
arithmetic itself. Posted invoices are append-only; a post adds SALE movements so on-hand = Σ movements.

Slice 4 adds stock and purchasing: `stock_movements` are append-only and on-hand is always Σ movements. FIFO
layers are derived by replaying the movements, so valuation agrees with on-hand. Posting a GRN writes the
`GRN-` number, one `GRN` movement and cost layer per stock line, updates the item last cost / supplier discount /
(optionally) selling price with `price_history` rows, and, on credit, a payable open item plus AP ledger entry that
raises the supplier balance. The seed has 12 posted GRNs over 60 days (`GRN-000083`–`GRN-000094`, next 95) and
3 drafts; 25 suppliers share opening AP balances so supplier balances equal Σ open items. Seeded GRNs never touch
the negative-stock or price-floor fixtures.

Slice 5 adds reports and administration. `lib/reports/catalogue.ts` holds the F18 catalogue (four reports are
live; the rest are greyed). `report_run` computes the four reports from the same mock tables, `report_export`
returns CSV (XLSX is not available yet), `report_print` renders a fixed-width text preview and `report_presets_*` stores
saved views per user. Company, settings, number-series, user and role commands validate in the mock, check
permissions first and append to a small `audit_log`.

Slice 6 adds the P1 pages. The seed now holds 8 quotations (`QT-000024`–`QT-000031`), 4 posted returns
(`SR-000009`–`SR-000012`), 6 cheques across every status, commission entries derived from seeded invoices
with a mechanic, and about 112 audit rows. Quotation save/convert and return posting keep money in integer
cents; a return writes append-only `SALE_RETURN` movements, a write-off for damaged lines and a negative AR
credit item when refunded to the account. A returned deposited cheque creates a new customer debit. Posting
an invoice with a mechanic appends a Pending commission entry. Admin/user/role/settings/invoice/GRN/receipt/
return/cheque changes now also append audit rows. `labels_preview_from_grn` encodes prices with the owner-only
`labels.price_code_key` and returns an internal EAN-13-style barcode when an item has none. The seed version is
now 6.

Named fixtures: `MOIL 4T2050 01` on-hand 2 (negative stock), **Lakmal Auto Garage** limit Rs 50,000 / balance
Rs 48,000 (credit warning), one on-hold customer, one with overdue items, a price-floor item (last cost Rs 1,200,
price Rs 1,450), yesterday's paid invoice, a same-day invoice to void, and the Lakmal credit-limit path.
On-account sales, receipts and voids now keep the customer balance equal to the sum of open items.

## Layout

```
src/lib/api/        Transport, typed client, contract DTOs, mock/ (only runtime.ts and tests import it)
src/lib/components/ LookupField, LineGrid, Money/Qty/Percent/Discount/Date inputs, WarningBanner,
                    ApprovalDialog, ErrorPanel, PrintPreview, Barcode, Confirm, Modal
src/lib/keyboard/   shortcut manager (global < screen < grid < dialog), key helpers, probe page
src/lib/shell/      Shell, menu, tabs, status bar, palette, help, calculator, lock, demo panel, screen registry
src/lib/session/    session + permission store
src/lib/format/     money, qty, pct, date (integer cents / thousandths / basis points)
src/lib/reports/    shared F18 report catalogue (permissions, groups, availability)
src/lib/i18n/       en.json and t()
src/screens/        screens; add new ones in screens/index.ts (registerScreens)
```

Rules enforced by lint: screens and the shell never import from `lib/api/mock` or `@tauri-apps/*`; all visible
text goes through `t()` (a test checks every key exists).

## Slice status

| Slice                                                                                    | Status |
| ---------------------------------------------------------------------------------------- | ------ |
| 1 Shell & platform                                                                       | Done   |
| 2 Counter sale (F06 S05–S11)                                                             | Done   |
| 3 After the sale & customers (invoice list/view/void, daily summary, cash-up, customers) | Done   |
| 4 Stock & purchasing (items, inventory, history, suppliers, GRN)                         | Done   |
| 5 Reports, settings, polish                                                              | Done   |
| 6 P1 extras (quotations, returns, cheques, mechanics, audit, backup, labels, printers)   | Done   |
