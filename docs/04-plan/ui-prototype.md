# UI-First Prototype Plan

A browser-only Svelte 5 + Vite + TypeScript build of the Storeline UI, running on a `MockTransport` with realistic seeded data. The shop owner and staff click through real workflows and give feedback **before** any Rust, Tauri or SQLite exists. It comes before M0 in [roadmap.md](roadmap.md). The shell, components, keyboard manager, theme and screens carry over into M0–M6. The mock backend is replaced.

Sources: [ui-guidelines.md](../02-architecture/ui-guidelines.md), [architecture.md](../02-architecture/architecture.md) §4–5, [data-conventions.md](../02-architecture/data-conventions.md), [tech-stack.md](tech-stack.md) §2 and §5, [users-and-roles.md](../01-overview/users-and-roles.md), and the feature specs named below. If this plan and a spec disagree, the spec wins. Where a spec is silent, the plan records a **prototype assumption** (`PA-nn`, §12) that the feedback sessions must confirm.

## 1. Purpose and success criteria

**Purpose:** confirm screen flow, keyboard model, density, wording and data presentation with the people who will use Storeline every day, while changes are still cheap.

A feedback session succeeds when:

| # | Criterion |
|---|---|
| SC-1 | After one guided run, a cashier enters and "prints" a 5-line cash invoice by keyboard alone in **≤ 30 s** (G1), timed by the built-in demo stopwatch. |
| SC-2 | Every acceptance script in §11 runs from start to finish without a mouse and without a dead end. |
| SC-3 | Owner, cashier and storekeeper can each find their daily tasks from the menu or `Ctrl+K` without help. |
| SC-4 | Each tester confirms or corrects every `PA-nn` that touches their work. Results are logged with the in-app feedback note (`Ctrl+Shift+F`). |
| SC-5 | Nobody mistakes it for the live system. A permanent **PROTOTYPE · demo data** badge shows in the status bar and on every print preview. |

**Deliberately fake:** authentication (plain-text demo PINs, no hashing, no idle timeout), persistence (one `localStorage` snapshot), printing (on-screen preview only), FIFO costing and GL (simplified mock arithmetic; no journals shown), tax (display of `tax.enabled = false` only), backups (status-bar text only), the data import (not present), and performance (120 items, not 20,000; see risk R5).

## 2. Screen inventory

Mock depth: **I** = interactive (reads and writes mock data), **D** = display-only (reads seeded or derived data, actions disabled or stubbed with a "not in prototype" toast).

| Id | Screen | Spec | Pri | Key interactions | Depth |
|---|---|---|---|---|---|
| S01 | Login | F01-FR-002 | P0 | User code + password or PIN; 5 wrong attempts → locked message (F01-AC-003 simulated) | I |
| S02 | Lock / quick switch | F01-FR-006 | P0 | `Ctrl+L` locks; PIN login as another user; previous user's drafts parked and hidden | I |
| S03 | App shell | ui-guidelines §1 | P0 | Menu, tabs, `Ctrl+K`, status bar, legend, `F1` help overlay, `F9` calculator | I |
| S04 | Dashboard | F18-FR-007 | P0 | Role-aware tiles (PA-07); quick actions; `Enter` on a tile drills down | D |
| S05 | Sales invoice | F06 §3.1–3.3 | P0 | `F2` new, line grid, `F3`/`F4`, `F5` pay, `F6` park, info strip, totals | I |
| S06 | Payment dialog | F06-FR-022…024 | P0 | Cash / cheque / card / on account tenders, change, warnings, `F5` post | I |
| S07 | Item search modal | F04-FR-010 | P0 | Live list, filters (category, make, vehicle, in stock), equivalents row | I |
| S08 | Customer search + quick create | F06-FR-020/021, F10-FR-001 | P0 | Search by code/name/phone; `Ins` quick create (name, address, phone) | I |
| S09 | Approval dialog | F01-FR-007 | P0 | Approver code + PIN + reason → single-use token | I |
| S10 | Print preview / reprint | F06-FR-031/034, F19-FR-004/005 | P0 | Dot-matrix 100-col and thermal 80 mm previews; "COPY n" on reprint | D |
| S11 | Parked drafts | F06-FR-010 | P0 | List own drafts (managers: all); `Enter` resumes in a tab | I |
| S12 | Invoice list / search | F06-FR-034 | P0 | Filter by number, date, customer, amount, status | I |
| S13 | Invoice view | F06-FR-032/033 | P0 | Read-only; `F8` reprint; Void (same day, reason, permission); Return → P1 stub | I |
| S14 | Daily sales summary | F06-FR-040 | P0 | Date + user; cash, credit, cheques, card, receipts, expected cash | D |
| S15 | Cash-up | F06-FR-041 | P0 | LKR denominations grid; difference; manager approval | I |
| S16 | Item list | F04 §5 | P0 | Search, filters, column chooser (cost columns gated) | I |
| S17 | Item card / edit | F04-FR-001/007/009 | P0 | Tabs General, Pricing, Stock editable; Fitments & Equivalents, Barcodes read-only | I |
| S18 | Customer list | F10 §5 | P0 | Search, group filter, balance column, on-hold flag | I |
| S19 | Customer card / edit | F10-FR-001/004 | P0 | Balance, overdue, credit available, open items, ledger with running balance | I |
| S20 | Inventory list | F05, F18 stock balance | P0 | On-hand, reorder level, low/negative flags; FIFO value gated (`items.view_cost`) | D |
| S21 | Item stock history | F05-FR-004 | P0 | Movements with running balance; `Enter` opens the source document | D |
| S22 | Supplier list + card | F12-FR-001/002 | P0 | Balance, open invoices, last GRN, ledger | D |
| S23 | GRN list | F13 §5 | P0 | Drafts and posted; filter by supplier and date | I |
| S24 | GRN entry | F13-FR-001…008 | P0 | Header, grid with price / disc % / cost / margin % / selling, landed cost, totals vs. supplier invoice, mock post | I |
| S25 | Reports index | F18 §4 | P0 | Catalogue grouped as in F18; unavailable reports greyed out | D |
| S26 | Report viewer | F18-FR-001/003 | P0 | Daily sales summary, invoice register, stock valuation, receivables ageing: filters → grid → totals → drill-down | D |
| S27 | Company profile | F02-FR-001 | P0 | Edit fields; next print preview shows the change (F02-AC-001) | I |
| S28 | Settings catalogue | F02-FR-003, §4 | P0 | Tabs per module; typed editors; validation; price-code key hidden from non-owners | I |
| S29 | Number series | F02-FR-002 | P0 | Edit prefix/next/padding; lower than last used is refused (F02-AC-002) | I |
| S30 | Users | F01-FR-003 | P0 | List, edit, deactivate, reset PIN; last-owner rule (F01-BR-003) | I |
| S31 | Roles & permission matrix | F01-FR-004 | P0 | Matrix of roles × permissions from users-and-roles §2; `Space` toggles | I |
| S40 | Quotations | F08 | P1 | List + entry reusing LineGrid; convert to invoice | I |
| S41 | Sales return from invoice | F07 | P1 | Pick lines from an invoice, refund method | I |
| S42 | Cheques / PDC register | F11 | P1 | Seeded cheques by status and due date | D |
| S43 | Mechanics + commission statement | F15 | P1 | List, card, statement | D |
| S44 | Audit log | F21 | P1 | Filtered list of mock audit rows written by mock commands | D |
| S45 | Backup & restore | F20 | P1 | History list, "Backup now" (fake progress) | D |
| S46 | Price tags & labels | F14 | P1 | Label sheet preview from a GRN; EAN-13 SVG | D |
| S47 | Printer profiles & templates | F19 | P1 | Profiles list; template preview with sample data | D |

## 3. Navigation map and tab model

```
Login ─► Shell ─┬─ Dashboard (home tab, pinned)
                ├─ Sales      Alt+S : New invoice (F2) · Parked drafts · Invoices · Daily summary · Cash-up · [Quotations, Returns P1]
                ├─ Stock      Alt+K : Inventory · Stock history · Counts · Adjustments · [Labels P1]
                ├─ Purchasing Alt+P : GRNs · New GRN
                ├─ Master data Alt+M : Items · Categories · Makes · Vehicles · Lists · Customers · Suppliers · Mechanics
                │                      (inside an invoice, Alt+M is the mechanic field, PA-02)
                ├─ Accounts   Alt+A : bank, books, vouchers · [Cheques P1]
                ├─ Reports    Alt+R : Reports index → viewer
                └─ Settings   Alt+T : Company · Settings · Number series · Users · Roles · [Backup, Printers, Audit P1]
```

Menu entries and palette entries are filtered by the session's permissions. A cashier never sees Settings (F01-AC-002). Accounts stays visible but disabled, so testers see where the ledger will go.

**Tab model** (`lib/shell/tabs.svelte.ts`):

- `Tab = { id, screen: ScreenId, params, title, state, dirty, ownerUserId }`. `state` holds the screen's runes state object, so drafts survive tab switches (ui-guidelines §1).
- **Singleton** screens (lists, settings, dashboard) focus the existing tab. **Multi-instance** screens (invoice, GRN, item card, customer card) open one tab per document. An invoice tab title is `Invoice · NEW` until it is posted, then the invoice number.
- At most 12 tabs. Opening a 13th asks to close the oldest clean tab.
- `Esc` on a clean tab at top level closes it. On a dirty document it asks "Park this draft? **Y**/N" (PA-04).
- The tab list and draft states persist to `localStorage`. A reload restores them. `Ctrl+L` parks and hides the current user's document tabs (F01-FR-006).

## 4. Shared components and keyboard contract

All live in `ui/src/lib/components/`. Each has Vitest + Testing Library tests for exactly the keys listed here.

| Component | Keyboard behaviour (must implement) |
|---|---|
| **LookupField** (items, customers, suppliers) | Typing filters live after 150 ms debounce. Exact code or barcode + `Enter` fills directly with no list. Partial text opens a dropdown (code, description, make, vehicle, bin, on-hand, price; cost columns never shown here). `↑↓` move, `PgUp/PgDn` page, `Enter` picks and moves to the next field, `Esc` closes the list and keeps the text, a second `Esc` clears it. `F10` (or `F3`/`F4` by entity) opens the full search modal seeded with the text. Scanner detection: ≥ 6 characters arriving < 30 ms apart and ending in `Enter` count as a scan → exact barcode lookup → line added (F04-AC-002; PA-14). |
| **LineGrid** | Spreadsheet model. `Enter` accepts the cell and moves right, and from the last editable cell to the first cell of the next row (a new row if needed). `Tab`/`Shift+Tab` move like `Enter` but never create rows. `↑↓` change row, `←→` change cell when not editing. `F2`-style edit is implicit: typing starts editing, `Esc` cancels the cell edit. `Ins` inserts a row above. `Ctrl+Del` deletes the row after a Confirm (default **N**). `Home/End` first/last cell, `Ctrl+Home/End` first/last row. Totals update live from the last `validate` response. Rows are virtualised above 50. |
| **MoneyInput** | Right-aligned, tabular figures. Accepts `1250`, `1,250`, `1250.5`, `1,250.50`. Rejects more than 2 decimals or letters with an inline message. Value is integer cents. Shows `1,250.50` on blur. `Esc` restores the previous value. |
| **QtyInput** | Like MoneyInput with 3 decimals, and only if the item's unit allows decimals (F04-FR-003). Value is integer thousandths. Trailing zeros are dropped on display. |
| **PercentInput** | `12.5` → 1250 bp. Used for discount %, margin %, settings. |
| **DiscountInput** | `10%` = percent, `50` = amount per unit (PA-05). Shows which one was understood. |
| **DateInput** | Displays `dd-mm-yyyy`. Accepts `ddmmyy`, `dd-mm-yy`, `dd-mm-yyyy`, `t` (business date), `+n`/`-n` days (NFR-LOC-002). Future dates refused except where the field allows them (cheque date). Value `YYYY-MM-DD`. |
| **Confirm** | Modal. `Y`/`N` act at once; `Enter` = highlighted safe default (NFR-USA-004); `Esc` = N. Focus is trapped. |
| **WarningBanner** | Appears above the action bar with `aria-live="assertive"`. One row per warning (icon, message, details such as item, on-hand, shortfall or limit, balance, new amount). Focus moves to it. `Ctrl+Enter` acknowledges all and re-submits with `acknowledged_warnings`; `Esc` returns to the field named in the warning. |
| **ApprovalDialog** | Shows the action and why it needs approval. Fields: approver code → PIN (masked) → reason (required). `Enter` moves on, `Enter` on reason submits, `Esc` cancels. Wrong PIN: inline error, focus back to PIN. Returns `{ approval_token }` (valid 2 min, single use). |
| **ErrorPanel** | Shows `ApiError.message` in plain words with the fix (NFR-USA-005). Focuses `details.field` if present. |
| **StatusBar** | Left: user · role · business date `dd-mm-yyyy` · printer (Ready / Offline) · last backup time · **PROTOTYPE** badge. Right: key legend of the active scope, at most 8 keys, `F1` for more. |
| **CommandPalette** (`Ctrl+K`) | Centred modal. Matches screens, actions ("New GRN", "Reset demo data", "Toggle theme") and documents by number (`INV-000231`) or item code. `↑↓`, `Enter` runs, `Esc` closes. Each row shows its shortcut. Results are filtered by permission. |
| **ModuleMenu** | `Alt+letter` opens a module and focuses its first entry. `↑↓`/`Enter` inside, `Esc` returns focus to the active tab. Collapse toggle `Ctrl+B` (PA-01). |
| **TabBar** | `Ctrl+Tab`/`Ctrl+Shift+Tab` cycle tabs (fallback `Alt+.`/`Alt+,` in the browser, PA-03). `Alt+1…9` jumps to a tab. |
| **DataList** (read-only lists) | Typing a printable character focuses the filter box (PA-16). `↑↓ PgUp PgDn Home End` move, `Enter` opens, `F8` prints or exports the list (stub). |
| **ReportViewer** | Filter panel (`Enter` through fields, `F5` runs), grid with group subtotals and a totals row, `Enter` drills down, `F8` print preview. Header shows shop name, title, filters, run time and user (F18-FR-003). |
| **PrintPreview** | Renders the fixed-width text from `print_preview` on a "paper" surface: 100-column dot-matrix or 42-column thermal. `F8` "prints" (toast + `printed_count`), `Esc` closes. |
| **Calculator** (`F9`) | Small popover; digits and operators. `Enter` = result, `Ctrl+Enter` pastes into the focused Money/Qty field, `Esc` closes. |

## 5. Keyboard map

Implemented by `lib/keyboard/` with scopes **global < screen < grid < dialog**. The innermost scope wins. Every registration carries a legend label (i18n key), so the status bar is always correct.

**Global (all screens):**

| Key | Action | Note |
|---|---|---|
| `F1` | Help overlay: all keys of the current screen | |
| `F2` | New invoice tab | Needs `sales.invoice.create` |
| `F3` | Item search modal | From anywhere; on the invoice it adds the picked item as a line |
| `F4` | Customer search | |
| `F5` | Save / post / finish (per screen) | Browser reload is suppressed |
| `F6` | Park draft | |
| `F8` | Print / reprint | |
| `F9` | Calculator | |
| `F10` | Search list for the current field | |
| `Esc` | Cancel / close / back | See §3 for tabs |
| `Enter`, `↑↓` | Accept and move on; move between rows and fields | |
| `Ctrl+K` | Command palette | |
| `Ctrl+L` | Lock / quick PIN switch | |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab | Fallback `Alt+.` / `Alt+,` (PA-03) |
| `Alt+S K P C U M A R T` | Open module (§3) | PA-01 |
| `Alt+1…9` | Go to tab n | |
| `Ctrl+B` | Collapse / expand menu | |
| `Ctrl+Shift+F` | Feedback note (prototype only) | |
| `Ctrl+Shift+D` | Demo panel (prototype only) | |

**Invoice (S05):** `F2` new · `F3` item · `F4` customer · `F5` open payment · `F6` park · `F8` reprint last · `Alt+M` mechanic · `Alt+E` salesperson · `Alt+V` vehicle no. · `Alt+D` invoice discount · `Alt+N` notes · `Ins`/`Ctrl+Del` row · `Ctrl+Enter` acknowledge warnings · `Esc` cancel (PA-04). Letters after `Alt+M` are PA-02.
**Payment (S06):** `Alt+1` cash · `Alt+2` cheque · `Alt+3` card · `Alt+4` on account · `Enter` next field · `F5` post · `Ctrl+Enter` acknowledge · `Esc` back to the invoice with nothing lost.
**GRN (S24):** `F4` supplier (in place of customer) · `F3` item · `Alt+X` extra costs · `F5` post · `F6` save draft · `F9` calculator (F13-FR-009).
**Lists (S12, S16, S18, S20, S22, S23):** typing filters · `Enter` open · `Ins` new (where allowed) · `F8` print · `Alt+F` focus filters.
**Role matrix (S31):** arrows move · `Space` toggles · `F5` save.

**Browser-reserved keys.** Chrome and Edge keep `Ctrl+Tab`, `Ctrl+W`, `Ctrl+T` and `Ctrl+N`. Slice 1 ships a key-probe page (`?probe=1`) and the demo runs in an app window (`msedge --app=http://localhost:5173 --start-fullscreen`). Tauri has no such limits, so the fallbacks are removed later.

## 6. Mock domain model

Hand-written in `ui/src/lib/api/contract/`, shaped like the `ts-rs` output we expect: snake_case fields as in the spec's Data sections (PA-15), `number` for every `i64`, string unions for enums.

```ts
export type Cents = number;          // Money, i64 cents
export type Milli = number;          // Qty, i64 thousandths
export type Bp = number;             // percent, basis points
export type Ymd = string;            // 'YYYY-MM-DD' business date
export type Iso = string;            // UTC timestamp

export interface Item { id: number; code: string; part_no: string; description: string; make: string; category: string;
  unit: string; unit_allows_decimals: boolean; is_stock: boolean; bin_location: string; selling_price: Cents;
  min_price: Cents | null; last_cost: Cents; margin_bp: Bp; last_supplier_discount_bp: Bp; reorder_level: Milli;
  reorder_qty: Milli; preferred_supplier_id: number | null; barcodes: string[]; fitments: Fitment[];
  equivalent_ids: number[]; is_active: boolean; row_version: number }
export interface Fitment { brand: string; model: string | null; is_universal: boolean }   // model null = all models
export interface ItemSearchHit { id: number; code: string; description: string; make: string; vehicles: string;
  bin_location: string; on_hand: Milli; selling_price: Cents; last_cost?: Cents }       // last_cost only with items.view_cost
export interface StockMovement { id: number; item_id: number; business_date: Ymd; type: 'OPENING'|'GRN'|'PURCHASE_RETURN'|
  'SALE'|'SALE_RETURN'|'COUNT_GAIN'|'COUNT_LOSS'|'ADJUST_IN'|'ADJUST_OUT'|'REVERSAL'; qty: Milli; unit_cost: Cents;
  source_type: string; source_no: string; party_name: string; user_code: string }
export interface Customer { id: number; code: string; name: string; address1: string; address2: string; address3: string;
  city: string; mobile: string; phone: string; group: 'RETAIL'|'MECHANIC'|'TRADE'|'OTHER'; credit_limit: Cents;
  credit_days: number; on_hold: boolean; balance: Cents; overdue: Cents; is_active: boolean; row_version: number }
export interface Supplier { id: number; code: string; name: string; city: string; mobile: string; terms_days: number;
  balance: Cents; is_active: boolean }
export interface InvoiceLine { line_no: number; item_id: number; item_code: string; description: string; qty: Milli;
  unit: string; unit_price: Cents; discount_bp: Bp; discount_amount: Cents; net_unit_price: Cents; amount: Cents;
  cost_amount?: Cents; approval_token?: string }
export interface Tender { kind: 'CASH'|'CHEQUE'|'CARD'|'ON_ACCOUNT'; amount: Cents; reference?: string;
  cheque?: { bank: string; branch: string; cheque_no: string; cheque_date: Ymd } }
export interface InvoiceDraft { draft_id: string; business_date: Ymd; customer_id: number | null; customer_name: string;
  customer_phone: string; salesperson_user_id: number; mechanic_id: number | null; vehicle_no: string;
  invoice_discount_bp: Bp; invoice_discount_amount: Cents; lines: InvoiceLine[]; tenders: Tender[]; notes: string }
export interface InvoiceTotals { gross: Cents; line_discount_total: Cents; invoice_discount: Cents; tax_total: Cents;
  rounding: Cents; net_total: Cents; paid_total: Cents; on_account: Cents; change_given: Cents; item_count: number;
  qty_total: Milli; cost_total?: Cents; profit?: Cents; margin_bp?: Bp }
export interface SalesInvoice extends Omit<InvoiceDraft, 'draft_id'> { id: number; number: string;
  status: 'POSTED'|'VOID'; totals: InvoiceTotals; printed_count: number; posted_at: Iso; posted_by: string;
  approved_by: string | null; void_reason: string | null; client_request_id: string }
export interface Warning { code: 'STOCK_NEGATIVE_WARNING'|'CREDIT_LIMIT_WARNING'|'CREDIT_OVERDUE_WARNING'|
  'CUSTOMER_ON_HOLD_WARNING'|'GRN_DUPLICATE_SUPPLIER_INVOICE'|'GRN_TOTAL_MISMATCH'; key: string; message: string;
  details: Record<string, string | number> }
export interface ValidateResponse<T> { totals: T; warnings: Warning[]; errors: FieldError[] }
export interface FieldError { field: string; line_no?: number; code: string; message: string }
export interface ApiError { code: 'VALIDATION'|'FORBIDDEN'|'NOT_FOUND'|'CONFLICT'|'AUTH_INVALID'|'AUTH_LOCKED'|
  'LAST_OWNER'|'PERIOD_CLOSED'|'APPROVAL_REQUIRED'|'PRINT_FAILED'; message: string; details?: Record<string, unknown> }
export interface GrnLine { line_no: number; item_id: number; qty: Milli; supplier_price: Cents; discount_bp: Bp;
  unit_cost: Cents; landed_unit_cost: Cents; margin_bp: Bp; selling_price: Cents; previous_selling_price: Cents;
  update_price: boolean; value: Cents; label_qty: Milli }
export interface Session { token: string; user: { id: number; code: string; full_name: string; roles: string[] };
  permissions: string[]; business_date: Ymd; settings: Record<string, unknown> }   // PA-10
```

Also defined: `User`, `Role`, `CompanyProfile`, `Setting`, `NumberSeries`, `Grn`, `ArOpenItem`, `ArEntry`, `Mechanic`, `CashUp`, `ReportResult { columns, rows, totals }`, `DashboardData`.

**Seed** (`mock/seed/`): a deterministic PRNG (fixed seed) builds the data, and all dates are relative to the business date, so the demo always looks current. Seed volumes:

| Entity | Count | Content |
|---|---|---|
| Items | 120 | Bajaj CT100, Discover 125, Pulsar 150, Platina, Boxer; Bajaj RE / RE 4S three-wheelers; TVS Apache, TVS King; Honda Dio, CD 125; Yamaha FZ, Ray ZR. Brake shoes, clutch plates, chain-sprocket kits, NGK spark plugs, cables, bulbs, filters, piston kits, bearings, mirrors; lubricants (4T 20W-50 1 L, gear oil, brake fluid, grease). Codes follow F04-FR-002 (`MBRK CT100 01`, `TPST RE205 02`). Bins `A-03-2`. LKR prices from Rs 180 to Rs 38,500. Includes 1 Sundry, 3 labour items (non-stock), 2 deactivated (one with stock), 8 items with EAN barcodes, 6 equivalent pairs, 1 litre-based item with decimal qty |
| Customers | 25 | Fictional Sinhala, Tamil and Muslim names and garages; groups Retail 12, Mechanic/Garage 8, Trade 5; codes `A0001`-style (F10-FR-001) |
| Suppliers | 15 | Fictional importers and distributors in Colombo, Kurunegala and Kandy; terms 30–60 days |
| Users | 5 | One per role. Demo codes and PINs are printed on the login screen in the prototype |
| Mechanics | 8 | For the `Alt+M` picker (commission itself is P1) |
| Posted invoices | 40 | Over the last 14 days, cash-heavy (~85 %), 2 void, mixed tenders; plus 3 parked drafts |
| GRNs | 15 | 12 posted over 60 days (these create the opening layers and movements), 3 drafts |
| Stock movements | ~450 | Derived from the opening count + GRNs + invoices, so on-hand = Σ movements |
| AR open items | ~30 | From credit invoices + opening balances, with ageing spread over all buckets |
| Cheques, audit rows | 6, ~100 | P1 screens only |

**Named fixtures** (used by the §11 scripts): `MOIL 4T2050 01` on-hand 2 (negative stock); customer **Lakmal Auto Garage** limit Rs 50,000, balance Rs 48,000 (F06-AC-006); one customer on hold; one with an overdue invoice; an item with last cost Rs 1,200 and price Rs 1,450 (price floor); yesterday's credit invoice with a receipt allocated (void refused, F06-AC-007); today's cash invoice (void allowed); a GRN draft set up for F13-AC-001 numbers.

**Shop identity:** a fictional "Sumudu Motor Spares", Kurunegala, with tagline "Dealers of Motorcycle & Three-Wheeler Parts", unless the owner agrees to use the real profile (decision D-1). No data is copied from `legacy/`. The `legacy-analyst` may provide counts and price ranges only, never names.

## 7. MockTransport design

```
screens ─► api client (lib/api/client.ts: api.sales.invoicePost(req) …)
              └─► Transport.call(cmd, req)   ◄── MockTransport | (later) TauriTransport | HttpTransport
                       └─► mock/handlers/<area>.ts  ─► mock/db.ts (in-memory tables) ─► persistence.ts (localStorage)
                                                     └─► mock/rules/*.ts (rounding, FIFO, search, ageing)
```

- `interface Transport { call<Req, Res>(cmd: CommandName, req: Req): Promise<Res> }` exactly as in architecture §5. `CommandName` is a string union in `contract/commands.ts`. The transport is picked by `VITE_TRANSPORT` (`mock` only in this prototype).
- **Session**: the mock keeps a token → user map. Every handler first checks permissions and returns `FORBIDDEN` the way `sl-app` will (rule 5). Screens hide controls by permission, but the mock still enforces them.
- **Commands implemented (P0)**. Names come from the spec "Backend commands" sections. Nothing is invented except where marked:
  - F01: `auth_login`, `auth_logout`, `auth_approve`, `users_list/get/create/update/deactivate/reset_secret`, `roles_list/get/update`, `permissions_catalogue`
  - F02: `company_get/update`, `settings_get_all`, `settings_update`, `number_series_list/update`, `printer_profiles_list`
  - F03: `refdata_list` (makes, categories, vehicle models, banks, units)
  - F04: `items_search`, `items_get`, `items_card`, `items_create`, `items_update`, `items_suggest_code`
  - F05: `stock_on_hand`, `stock_history`, `stock_valuation`
  - F06: `sales_invoice_new_draft/save_draft/list_drafts/validate/post/get/search/void/print`, `sales_day_summary`, `cash_up_create/post`
  - F10 / F12: `customers_search/get/create/update/card`, `ar_ledger`, `ar_open_items`, `ar_ageing`, `suppliers_search/get/card`, `ap_ledger`
  - F13: `grn_new_draft`, `grn_save_draft`, `grn_calculate_line`, `grn_validate`, `grn_post`, `grn_get`, `grn_search`
  - F18 / F19 / F20: `dashboard_get`, `report_run`, `print_preview`, `backup_list` (status bar)
- **Mock rules live only in `mock/rules/`**: line amount and discount rounding (data-conventions §2), retail rounding (F13-BR-002/003), simplified FIFO layers, ageing buckets, search ranking. Their unit tests are named after spec ids (`f13_ac_001_grn_pricing_605`, `f06_ac_002_on_account_balance`). These become golden expectations for the Rust tests later. Screens never import from `mock/`; a lint rule (`no-restricted-imports`) enforces this.
- **Validate and post**: `sales_invoice_validate` returns `{ totals, warnings, errors }`. `sales_invoice_post` re-validates (F06-BR-007). If an unacknowledged warning remains, it returns `VALIDATION` with the warnings. A price below the floor without permission returns `APPROVAL_REQUIRED` with `details.action = 'sales.invoice.price_below_cost'` and the line number (PA-09). Walk-in with an on-account balance returns F06-AC-003's message.
- **Idempotency**: the mock stores `client_request_id → response`. A repeat returns the first result. The UI makes one UUID v7 per draft and reuses it on retry (F06-AC-005).
- **Latency**: reads 40–120 ms, posts 150–250 ms (random jitter). The demo panel offers profiles 0 / normal / slow 1.5 s, so loading and disabled states can be tested.
- **Demo panel** (`Ctrl+Shift+D`, prototype build only): latency profile; printer offline (print fails with a retry dialog, posting still succeeds, F19-FR-010); "drop next response after commit" (shows the retry returning the same invoice); force `CONFLICT` on the next master save; simulate barcode scan (pick an item and send its EAN as fast keystrokes); stopwatch from `F2` to post; reset demo data; export feedback notes as JSON.
- **Persistence**: after every mutating command, the whole DB snapshot is saved to `localStorage['storeline-proto:v<seedVersion>']` (≈ 1 MB at seed volumes). Changing the seed version resets automatically. Reset: palette command, demo panel, or `?reset=1`.

## 8. Visual design direction

A calm, high-contrast desktop tool, not a SaaS admin template: dense tables, strong typography, square-ish geometry, colour reserved for meaning.

| Token group | Light | Dark | Notes |
|---|---|---|---|
| `--bg` / `--surface` / `--surface-2` | `#F4F5F7` / `#FFFFFF` / `#EEF0F3` | `#0E1216` / `#151B21` / `#1C242C` | Surfaces separated by 1 px borders, no heavy shadows |
| `--text` / `--text-muted` | `#101418` / `#4A5562` | `#E8ECF0` / `#9AA6B2` | Body contrast ≥ 7:1 |
| `--primary` | `#0B6E5F` deep teal | `#2BB39A` | Post, primary action, active tab underline |
| `--focus` | `#F2A900` amber, 2 px ring + 2 px offset | same | Always visible; focused grid cell gets an amber outline + tinted fill |
| `--danger` / negative amounts | `#C0262D` | `#FF6B6B` | Negatives red with a minus sign (not brackets) |
| `--warning` / `--warning-bg` | `#8A5300` / `#FFF3D6` | `#F5B94A` / `#3A2A0A` | WarningBanner |
| `--sidebar` | `#14202B` navy (both themes) | `#0A1118` | Gives the "product" identity |

- **Type:** Inter (self-hosted woff2, no CDN, works offline) with `font-variant-numeric: tabular-nums` on all numbers; JetBrains Mono for item codes, document numbers and print previews. Base 15 px; counter screens (S05, S06) 17 px; invoice net total 34 px semibold; table headers 12 px upper-case, letter-spaced.
- **Density:** 4 px spacing scale. Row height 32 px (meets the 32 px minimum target). Inputs 32 px. Radius 4 px. Icons always with a text label (ui-guidelines §5).
- **Money:** `Rs 1,234.50` in totals and headers; bare `1,234.50` in grid columns whose header says `Rs`. Dates `dd-mm-yyyy`.
- **States:** a dirty tab shows a dot. A posted document has a green "POSTED" pill; VOID has a red diagonal watermark. Read-only fields have no border and a `--surface-2` fill.
- **Print preview:** off-white paper (`#FBFAF5`) with a faint perforated edge for dot-matrix and a narrow roll for thermal, monospace, "PROTOTYPE" watermark.
- **1366×768 rules:** layout must fit at 1366×728 (taskbar allowance). Budget for the invoice screen: tab bar 36 + header 84 + grid (header 32 + ≥ 10 rows × 32) + info strip 40 + status bar 32 ≈ 544 px, leaving room. The totals panel is a fixed 300 px column on the right. The menu auto-collapses to a 64 px rail (icon + short label) on counter screens and below 1440 px width. No horizontal scroll on any P0 screen at 1366. Playwright takes screenshots at 1366×768 and 1920×1080 in both themes.
- **Themes:** `data-theme="light|dark"` on `<html>`, toggled from the palette and stored per user.

## 9. Folder structure

```
ui/
├─ package.json, pnpm-lock.yaml, vite.config.ts, svelte.config.js, tsconfig.json (strict), eslint.config.js, .prettierrc
├─ playwright.config.ts, e2e/                    keyboard flows = §11 scripts
└─ src/
   ├─ main.ts, App.svelte
   ├─ lib/api/
   │  ├─ transport.ts                            Transport interface              (kept)
   │  ├─ client.ts                               typed api.<area>.<method>        (replaced by codegen client)
   │  ├─ types.ts                                re-exports contract/ → the one import point for screens
   │  ├─ contract/                               hand-written DTOs + commands.ts  (deleted when generated/ exists)
   │  ├─ generated/                              empty; reserved for ts-rs output (never hand-edited)
   │  └─ mock/  MockTransport.ts, db.ts, persistence.ts, latency.ts, handlers/, rules/, seed/, demo-panel/
   ├─ lib/components/                            §4 components + tests
   ├─ lib/keyboard/                              shortcut manager, scopes, legend, probe page
   ├─ lib/shell/                                 Shell, ModuleMenu, TabBar, StatusBar, CommandPalette, LockScreen, tabs.svelte.ts, screen registry
   ├─ lib/session/                               session, permissions, settings stores
   ├─ lib/format/                                money.ts, qty.ts, pct.ts, date.ts (format/parse only)
   ├─ lib/i18n/                                  en.json + t()
   ├─ lib/theme/                                 tokens.css, light.css, dark.css, print-preview.css, fonts/
   └─ screens/  f01-auth/ f02-settings/ f04-items/ f05-stock/ f06-sales/ f10-customers/ f12-suppliers/ f13-purchasing/ f18-reports/
                (each screen per the ui-screen skill: <Name>Screen.svelte, <name>.state.svelte.ts, <name>.keys.ts, <Name>Screen.test.ts)
```

This matches tech-stack §2 `ui/`. The only additions are `contract/` (temporary), `mock/` (inside `lib/api/`, as tech-stack names MockTransport there), `shell/`, `session/`, `format/` and `theme/`.

## 10. Build slices

Every slice ends green on `pnpm -C ui check && pnpm -C ui lint && pnpm -C ui test && pnpm -C ui build` (`build` includes the < 500 KB gzip budget check). It also ends with a running demo (`pnpm -C ui dev`) and its Playwright flows (`pnpm -C ui e2e`). These are the UI half of `cargo xtask ci`. There is no Rust yet.

| # | Slice | Deliverables | Extra verification |
|---|---|---|---|
| 1 | **Shell & platform** | Vite + Svelte 5 + TS strict scaffold; tokens and both themes; fonts; i18n; format helpers; keyboard manager + key probe; Transport, MockTransport, persistence, latency, demo panel; seed for users, roles, company, settings, items, customers; S01 login, S02 lock, S03 shell (menu, tabs, palette, status bar, `F1`, `F9`); S04 dashboard (static tiles) | Vitest: money/qty/date parse and format, shortcut scopes. e2e: login → `Ctrl+K` "items" → tab opens → `Ctrl+L` → PIN as another user. Key-probe results recorded in §12 PA-03 |
| 2 | **Counter sale** | LookupField, LineGrid, Money/Qty/Discount inputs, Confirm, WarningBanner, ApprovalDialog, ErrorPanel, PrintPreview; S05–S11; invoice handlers + rules; idempotency; invoice seed | Component key tests per §4. e2e scripts A1–A7. Stopwatch run ≤ 30 s recorded |
| 3 | **After the sale & customers** | S12–S15; S18–S19 incl. quick-create and ledger; dashboard bound to `dashboard_get`; void and reprint | e2e A8, A13. Ledger running balance = customer balance (mock rule test) |
| 4 | **Stock & purchasing** | S16–S17 item list and card/edit; S20–S21 inventory and history; S22 suppliers; S23–S24 GRN with `grn_calculate_line`, extra-cost spread, mock post (movements, layers, last cost, price history) | Rule tests F13-AC-001/002/003. e2e A9. On-hand = Σ movements after posting |
| 5 | **Reports, settings, polish** | S25–S26 (4 reports); S27–S31; permission gating audit; 1366×768 and dark-theme screenshot pass; feedback note export; demo script cards | e2e A10–A12. Screenshot set reviewed. Full §11 run-through |
| 6 | **P1 extras** (optional) | S40–S47 in owner-priority order, each reusing slice 2–4 components | Per-screen e2e smoke test |

## 11. Demo acceptance checklist

Run each script keyboard-only at 1366×768, in both themes at least once. Demo users: Owner, Manager, Cashier, Storekeeper, Accountant (codes and PINs on the login screen).

- **A1 Five-line cash invoice ≤ 30 s (Cashier).** `F2` → scan EAN (demo panel) → `plug ct100` `Enter` `Enter` → type an exact code `Enter` → qty `2` `Enter` → `F3` `chain disc` pick → `oil 4t` pick → `F5` (cash field pre-filled with amount due and selected, PA-06) → type `10000` → change shown → `F5` → preview shows the invoice number → `Esc` → a new blank invoice has focus. Stopwatch ≤ 30 s.
- **A2 Negative stock.** Sell 3 × `MOIL 4T2050 01` (on-hand 2) → banner "On hand 2, short by 1" → `Ctrl+Enter` → posts; inventory shows −1.
- **A3 Credit limit (F06-AC-006).** `F4` Lakmal Auto Garage → Rs 5,000 on account → credit-limit warning → `Ctrl+Enter` → posts; customer card balance Rs 53,000.
- **A4 Walk-in balance (F06-AC-003).** Walk-in, total 5,000, cash 2,000 → refused: "Select an account customer for the balance"; focus moves to the customer field.
- **A5 Price below cost (F06-AC-004).** Cashier enters Rs 1,100 for the floor item → approval dialog → Manager code + PIN + reason → posts; the invoice view shows the approver.
- **A6 Drafts.** Two invoice tabs with lines → `Ctrl+Tab` between them, nothing lost → `F6` park → `Ctrl+L` as Storekeeper: drafts not visible → back as Cashier → Parked drafts → `Enter` resumes.
- **A7 Double post (F06-AC-005).** `F5` `F5` quickly → one invoice. Turn on "drop next response" → post → retry → the same number comes back.
- **A8 Reprint and void.** Invoices → today's cash invoice → `F8` → preview says "COPY 1". Void with a reason → VOID watermark. Yesterday's allocated invoice → void refused with a reason.
- **A9 GRN (Storekeeper).** New GRN → `F4` supplier → supplier invoice no. → line: price 500, disc 10 %, margin 35 % → cost 450.00, selling 605 (F13-AC-001) → second line inherits 10 % / 35 % (F13-AC-003) → freight Rs 1,000 spread → totals vs. supplier total → `F5` → item card shows the new last cost, price history and the purchase.
- **A10 Gating (Cashier).** No Settings in the menu, nothing for "settings" in `Ctrl+K` (F01-AC-002). Item card has no cost or margin (F04-AC-004). The invoice info strip has no cost. Reports have no GP columns (F18-AC-004).
- **A11 Owner tour.** Dashboard with GP → receivables ageing → stock valuation → drill-down to item history → toggle theme.
- **A12 Settings.** Number series below the last used number refused (F02-AC-002). Change the shop phone → the next print preview shows it (F02-AC-001).
- **A13 Day end.** Daily summary for the Cashier → cash-up with a Rs 500 short → manager approval → saved.

## 12. Risks, assumptions and replacement plan

**Risks**

| # | Risk | Mitigation |
|---|---|---|
| R1 | Testers think the product is nearly finished | PROTOTYPE badge and watermark; say in every session that no data is saved for real |
| R2 | Browser grabs keys (`Ctrl+Tab`, `F5`, `F6`, `Alt+letter` menus) | App-mode window, key probe in slice 1, documented fallbacks |
| R3 | Mock rules drift from the Rust rules | Mock rule tests are named after spec ids and become Rust golden cases. Mock code is deleted, not ported |
| R4 | Hand-written DTOs differ from the `ts-rs` output | Spec field names, one `types.ts` import point, spike S4 compares them early in M0 |
| R5 | Search feels fast on 120 items but must work on 20,000 | Demo panel "large catalogue" generates 20,000 synthetic items in memory (not persisted) to test list rendering. Real search speed is S1's job |
| R6 | Feedback turns into new scope | Feedback log is triaged against the specs. Spec changes go through the `edit-spec` skill and the owner (D1–D13 unchanged unless the owner says so) |

**Prototype assumptions** (spec silent; confirm in sessions, then move into ui-guidelines or the feature spec):

| # | Assumption |
|---|---|
| PA-01 | Module keys `Alt+S` Sales, `K` Stock, `P` Purchasing, `C` Customers, `U` Suppliers, `M` Mechanics, `A` Accounts, `R` Reports, `T` Settings; `Ctrl+B` collapses the menu |
| PA-02 | Inside the invoice, `Alt+M` is the mechanic field (F06 §5) and overrides the module key. Other invoice Alt keys (`E V D N`) are prototype choices |
| PA-03 | `Ctrl+Tab` fallback in the browser is `Alt+.` / `Alt+,`. `Alt+1…9` jumps to tabs |
| PA-04 | `Esc` on a dirty document asks "Park this draft?" with Y as the highlighted default (keeping work is the safe choice). It never discards silently |
| PA-05 | Discount entry: `10%` = percent, plain number = amount per unit |
| PA-06 | The cash tender is pre-filled with the amount due and selected, so `F5 F5` posts an exact-cash sale |
| PA-07 | The dashboard shows role-specific tiles for Cashier (own-day sales, parked drafts), Storekeeper (low stock, GRN drafts) and Accountant (receivables, payables, cheques due). F18-FR-007 defines only the owner dashboard |
| PA-08 | Search ranking: exact code > barcode > code prefix > part no. > all-words match; in-stock first within a rank. No typo tolerance, because FTS5 prefix search will not have it |
| PA-09 | Warning and error codes `CREDIT_LIMIT_WARNING`, `CREDIT_OVERDUE_WARNING`, `CUSTOMER_ON_HOLD_WARNING`, `APPROVAL_REQUIRED` (only `STOCK_NEGATIVE_WARNING` is named in architecture §4) |
| PA-10 | `auth_login` returns the session with permissions, business date and non-secret settings |
| PA-11 | After posting, the print preview opens in place of real printing; copies follow `sales.copies_cash/credit` as a label only |
| PA-12 | Cash-up denominations: notes Rs 5,000 / 2,000 / 1,000 / 500 / 100 / 50 / 20; coins Rs 10 / 5 / 2 / 1 |
| PA-13 | Item search shows equivalents as indented rows under a hit (F04-FR-006) |
| PA-14 | Scanner detection: ≥ 6 characters, < 30 ms apart, ending in `Enter` |
| PA-15 | DTO fields are snake_case, matching the spec Data sections |
| PA-16 | In read-only lists, typing a printable character focuses the filter box |

**Replace when the Rust backend lands**

| Prototype part | Replaced by | When |
|---|---|---|
| `lib/api/contract/` | `lib/api/generated/` from `cargo xtask codegen`; `types.ts` re-points | M0 (S4) |
| `client.ts` (hand-written) | Generated typed client | M0 |
| MockTransport as the runtime transport | `TauriTransport` / `HttpTransport`. MockTransport stays for component tests with small fixtures | M0 |
| `mock/rules`, `mock/handlers`, seed | Rust services. Rule tests become Rust golden cases. Seed is kept as anonymised `sl-cli seed` input | M1–M6 per feature |
| `localStorage` snapshot and drafts | `sales_invoice_save_draft` / `sales_drafts`, GRN drafts in SQLite; tab layout only stays in `localStorage` | M4 / M3 |
| Plain-text demo PINs, no idle timeout | F01 auth (Argon2id, lockout, idle timeout per role) | M1 |
| Print preview from mock text | `print_preview` / `print_document` from `sl-infra-print` | M4 |
| Demo panel, feedback note, PROTOTYPE badge, browser key fallbacks | Removed (`import.meta.env.VITE_PROTOTYPE` guard; tree-shaken) | M0 |
| Confirmed `PA-nn` | Written into ui-guidelines.md / feature specs via `edit-spec` | After the feedback sessions |
