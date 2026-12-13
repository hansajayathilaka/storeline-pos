# Storeline UI (UI-first prototype)

Svelte 5 (runes) + Vite + TypeScript strict. This is **slice 3 "After the sale & customers"** of the
[UI-first prototype plan](../docs/04-plan/ui-prototype.md). It runs in a browser on a `MockTransport`
with seeded demo data; there is no Rust backend yet. The shell, components, keyboard manager and theme
carry over to M0–M6; the mock backend is replaced.

## Commands

```sh
pnpm install          # once
pnpm dev              # http://localhost:5173
pnpm check            # svelte-check, TypeScript strict
pnpm lint             # ESLint + Prettier --check   (pnpm format fixes formatting)
pnpm test             # Vitest + Testing Library
pnpm build            # production build + bundle budget (< 500 KB gzip, fonts excluded)
pnpm e2e              # Playwright keyboard flows (first: pnpm exec playwright install chromium)
```

URL switches: `?reset=1` restores the seed, `?probe=1` opens the key-probe page.

## Demo users (shown on the login screen)

| Code    | Name                  | Role        | PIN    |
| ------- | --------------------- | ----------- | ------ |
| `OWNER` | Sumudu Perera         | Owner       | `1111` |
| `MGR`   | Nimali Fernando       | Manager     | `2222` |
| `CASH`  | Kasun Jayasinghe      | Cashier     | `3333` |
| `STORE` | Ranjith Bandara       | Storekeeper | `4444` |
| `ACC`   | Dilani Wickramasinghe | Accountant  | `5555` |

On the login and lock screens `Alt+1…5` picks a user. Five wrong PINs lock that user for 5 minutes.

## Screens in this slice

| Screen                               | Route id              | What works                                                                                                            |
| ------------------------------------ | --------------------- | --------------------------------------------------------------------------------------------------------------------- |
| Invoice (S05)                        | `sales.invoice.new`   | Header, item lookup and `F3` search, editable line grid, discounts, totals, payment, park, reprint, approval          |
| Item search (S07)                    | modal                 | Live search, category/make/vehicle/in-stock filters, barcode Enter, equivalents                                       |
| Customer search + quick create (S08) | modal                 | Code/name/phone search, walk-in, `Ins` quick create                                                                   |
| Payment (S06)                        | modal                 | Cash, cheque, card, on account, change, warnings, `Ctrl+Enter` acknowledgement                                        |
| Approval (S09)                       | modal                 | Approver code + PIN + reason, single-use token, price-below-floor path                                                |
| Print preview (S10)                  | modal                 | Dot-matrix 100 col and thermal 42 col, COPY n, PROTOTYPE watermark                                                    |
| Parked drafts (S11)                  | `sales.drafts`        | Own drafts (managers see all), `Enter` resumes, survives reload and quick switch                                      |
| Invoice list / search (S12)          | `sales.invoices`      | Number/customer/date/amount/status filters, keyboard list, `Enter` opens, `F8` reprint                                |
| Invoice view (S13)                   | `sales.invoice.view`  | Read-only header, lines, totals and tenders; `F8` reprint with COPY n; same-day Void with reason (reversal movements) |
| Daily sales summary (S14)            | `sales.daily_summary` | Date + user; cash, credit, cheques, card, receipts, expected cash; cashiers see their own day                         |
| Cash-up (S15)                        | `sales.cash_up`       | LKR denomination grid, expected vs counted, difference, supervisor approval when short/over                           |
| Customer list (S18)                  | `customers.list`      | Search, group filter, balance/overdue/on-hold columns, `Ins` create, `Enter` opens the card                           |
| Customer card (S19)                  | `customers.card`      | Profile and edit, credit/available/overdue, open items, ledger with running balance, quick receipt, links to invoices |

Slice 1 (shell, login/lock, dashboard, command palette, calculator, themes) is unchanged. The dashboard
now reads `dashboard_get`: today's sales, gross profit gated by permission, stock and receivable figures,
parked drafts and recent invoices for the signed-in role.

## Keys in this slice

Global: `Ctrl+K` palette · `F1` help · `F2` new invoice · `F9` calculator · `Ctrl+L` lock / quick switch ·
`Alt+S K P C U M A R T` modules · `Alt+1…9` tab n · `Ctrl+Tab` / `Alt+.` next tab · `Ctrl+B` menu rail ·
`Esc` closes a tab (asks to park a dirty draft) · `Ctrl+Shift+D` demo panel · `Ctrl+Shift+F` feedback.

Invoice: `F3` item search · `F4` customer · `F5` payment · `F6` park · `F8` reprint last · `Alt+M` mechanic ·
`Alt+E` salesperson · `Alt+V` vehicle · `Alt+D` invoice discount · `Alt+N` notes · `Ctrl+Enter` acknowledge.
Line grid: `Enter` right then down · `↑↓` rows · `Ins` add item · `Ctrl+Del` delete row · `Home/End` first/last cell.
Payment: `Alt+1` cash · `Alt+2` cheque · `Alt+3` card · `Alt+4` on account · `F5` post · `Ctrl+Enter` acknowledge · `Esc` back.
Drafts: `↑↓` move · `Enter` resume · `F5` refresh. Lists: typing filters, `Enter` opens.
Invoice list: `↑↓` move · `Enter` open · `F5` search · `F8` reprint · `Alt+F` filters.
Invoice view: `F8` reprint · `Alt+V` void · `Alt+R` return (P1 stub) · `F5` reload.
Daily summary: `F5` run · `Alt+U` cash-up. Cash-up: `F5` save · `Alt+R` reload.
Customer list: `↑↓` · `Enter` open · `Ins` new · `F5` refresh. Customer card: `Alt+R` receipt · `Alt+E` edit · `F5` refresh.

Run the demo in an app window (`msedge --app=http://localhost:5173 --start-fullscreen`); `?probe=1` tells you
which keys the browser lets the page see.

## What is mocked

Everything behind `lib/api/mock/`: authentication (plain-text PINs, no idle timeout), persistence (one
`localStorage` snapshot, key `storeline-proto:v<seed>`), latency (demo panel: instant / normal / 1.5 s),
printer status, 120 items, 25 customers, 15 suppliers, 8 mechanics, 40 posted invoices (`INV-000191`–`INV-000230`,
next `INV-000231`), 3 parked drafts, company profile, settings, number series, backups and the dashboard figures.

Slice 3 adds the receivables mock: `ar_open_items` (one or two opening debit items per customer so
`Σ open = customer balance`), `ar_entries` (ledger with running balance), receipts (`RC-000119` next),
cash-ups and the ageing query. An on-account invoice creates an open item plus a debit; a receipt allocates
oldest due first, any remainder becomes an advance, and both update the customer balance atomically. Void
reverses stock and any receivables debit, refuses an invoice with an allocated receipt, and keeps the number.

Invoice rules live in `lib/api/mock/rules/` (`invoice.ts`, `print.ts`) with tests named after spec ids: line
rounding, invoice discounts, stock-negative and credit warnings, the price floor with a single-use approval token,
idempotent posting and COPY labels. The UI receives computed lines and totals from the mock; it never does pricing
arithmetic itself. Posted invoices are append-only; a post adds SALE movements so on-hand = Σ movements.

Named fixtures: `MOIL 4T2050 01` on-hand 2 (negative stock), **Lakmal Auto Garage** limit Rs 50,000 / balance
Rs 48,000 (credit warning), one on-hold customer, one with overdue items, a price-floor item (last cost Rs 1,200,
price Rs 1,450), yesterday's paid invoice, a same-day invoice to void, and the Lakmal credit-limit path.
On-account sales, receipts and voids now keep the customer balance equal to the sum of open items.

## Layout

```
src/lib/api/        Transport, typed client, contract DTOs, mock/ (only runtime.ts and tests import it)
src/lib/components/ LookupField, LineGrid, Money/Qty/Percent/Discount/Date inputs, WarningBanner,
                    ApprovalDialog, ErrorPanel, PrintPreview, Confirm, Modal
src/lib/keyboard/   shortcut manager (global < screen < grid < dialog), key helpers, probe page
src/lib/shell/      Shell, menu, tabs, status bar, palette, help, calculator, lock, demo panel, screen registry
src/lib/session/    session + permission store
src/lib/format/     money, qty, pct, date (integer cents / thousandths / basis points)
src/lib/i18n/       en.json and t()
src/screens/        screens; add new ones in screens/index.ts (registerScreens)
```

Rules enforced by lint: screens and the shell never import from `lib/api/mock` or `@tauri-apps/*`; all visible
text goes through `t()` (a test checks every key exists).

## Slice status

| Slice                                                                                    | Status   |
| ---------------------------------------------------------------------------------------- | -------- |
| 1 Shell & platform                                                                       | Done     |
| 2 Counter sale (F06 S05–S11)                                                             | Done     |
| 3 After the sale & customers (invoice list/view/void, daily summary, cash-up, customers) | Done     |
| 4 Stock & purchasing                                                                     | Planned  |
| 5 Reports, settings, polish                                                              | Planned  |
| 6 P1 extras                                                                              | Optional |
