# F08 — Quotations & Proforma Invoices

## 1. Purpose
Give customers a written price offer or proforma invoice without touching stock or accounts, and turn it into an invoice when they accept.

## 2. Actors
Cashier, Manager.

## 3. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F08-FR-001 | Create: date, valid until (default + `quotations.valid_days`), customer (account or typed name/address/phone), salesperson, mechanic, lines (item or Sundry, qty, price, discount), notes/terms. | M |
| F08-FR-002 | Type **Quotation** (`QT-`) or **Proforma invoice** (`PF-`); each has its own title and number series. | M |
| F08-FR-003 | Status: Draft → Issued → Converted / Expired (automatic after valid-until) / Cancelled. Editing an issued document creates a new revision; old revisions are kept. | M |
| F08-FR-004 | **Convert to invoice**: opens an invoice draft with the customer and lines at the quoted prices. If the quote has expired, the user may re-price at current prices. Partial conversion is allowed. | M |
| F08-FR-005 | Print / PDF on A4, A5 or dot-matrix. | M |
| F08-FR-006 | Search by date, number, customer or status; quotation report (F18). | M |
| F08-FR-007 | Duplicate as a new quotation. | C |

## 4. Business rules
- F08-BR-001 No effect on stock, receivables, the ledger or commission.
- F08-BR-002 Price-floor and stock checks are shown for information only.

## 5. Screens
Quotation entry (laid out like an invoice) · List · View (Print, Convert, Duplicate, Cancel).

| Key | Action |
|---|---|
| `↑` `↓` `Home` `End` | Move in the list |
| `Enter` | Open the selected quotation |
| `F2` | New quotation |
| `F3` / `F4` | Find item / customer while editing |
| `F5` | List: refresh. Editing: save. View: convert to an invoice |
| `F8` | Print (view) |
| `Alt+I` | Issue a draft (view) |
| `Alt+D` | Duplicate; the new draft opens for editing (view) |
| `Alt+X` | Cancel with a reason (view; issued or expired only) |
| `Esc` | Back |

## 6. Data
`quotations` (id, number, kind QUOTE/PROFORMA, revision, business_date, valid_until, status, customer_id NULL, customer snapshot, salesperson_user_id, mechanic_id NULL, gross, discount, net_total, notes, superseded_by, cancel and print fields). Migration 0030. No tax column: quotations carry no tax in this build (F17 applies on the invoice).
`quotation_lines` (id, quotation_id, line_no, item_id NULL, description, qty, unit_price, discount_bp, discount_amount, net_unit_price, amount, price_reason, converted_qty)
`quotation_invoice_links` (id, quotation_id, quotation_line_id, invoice_id, qty): one row per quantity put on an invoice draft. Removed only when that draft is discarded; kept once the invoice posts.

Built in slice 6 (sl-domain `quotations.rs`, sl-app `quotations.rs`, sl-infra-sqlite `repo/quotations.rs`):

- Statuses: DRAFT, ISSUED, CONVERTED, CANCELLED are stored; EXPIRED is shown for an ISSUED quotation whose valid-until date is before today (F08-AC-003). The number is taken from the QT- or PF- series when the quotation is first issued.
- Revisions: `quotation_revise` opens a DRAFT with the same number and the next revision. The issued revision stays as it was; when the new revision is issued the old one gets `superseded_by`. A quotation is revised only while nothing has been converted. The list shows the latest revision of each number.
- Conversion (`quotation_convert_to_invoice`): opens a sales invoice DRAFT with the customer, notes, lines and quoted prices. `lines` picks quantities (partial conversion); a quotation becomes CONVERTED when every line is fully converted. An expired quotation converts only with `reprice` (stock lines take today's selling price). Discarding that invoice draft (`sales_invoice_discard_draft`) gives the quantities back and returns a CONVERTED quotation to ISSUED.
- Cancel needs a reason and an issued quotation with nothing converted. Duplicate (F08-FR-007) copies the kind, customer, lines and notes into a new DRAFT.
- Validation (`quotation_validate`) prices a draft without saving it. The price-floor and stock findings are warnings (`PRICE_BELOW_COST`, `STOCK_SHORT`) and never block issue (F08-BR-002).
- Print (`quotation_print`) uses the F19 pipeline: A4, A5 and dot-matrix templates seeded by 0030; the title is QUOTATION or PROFORMA INVOICE. A draft does not print. Printing counts a copy.
- No stock, receivable, ledger or commission row is written by any quotation command (F08-AC-001, F08-BR-001).
- Idempotency: `quotation_new_draft`, `quotation_duplicate` and `quotation_convert_to_invoice` take `client_request_id`.

Decisions taken in slice 6 (the spec is silent or open):

- Conversion refused for an expired quotation unless re-priced, rather than converting silently at the old prices.
- The UI's quotation draft carries the backend id from `quotation_new_draft`, so each draft is one quotation. A draft abandoned before save stays as a DRAFT row (there is no discard in the UI yet).
- Header totals carry no invoice-level discount: discounts are per line.

## 7. Backend commands
Built: `quotation_new_draft`, `quotation_validate`, `quotation_save`, `quotation_list` (the search of F08-FR-006), `quotation_get` (by id or number), `quotation_issue`, `quotation_revise`, `quotation_cancel`, `quotation_duplicate`, `quotation_discard_draft`, `quotation_convert_to_invoice`, `quotation_print`.

## 8. Acceptance criteria
- F08-AC-001 Issuing a quotation leaves stock and the ledger unchanged.
- F08-AC-002 Converting a 3-line quotation opens an invoice draft with the same lines and prices.
- F08-AC-003 A quotation past its valid-until date shows as Expired.

## 9. Status
Backend and bridge wiring built in slice 6 (see §6 and §7). Print, duplicate and cancel are on the quotation screen (§5). Not built: a Revise action on the screen (the command exists), the quotation report in the F18 catalogue, the expired-quotation re-price prompt in the screen (the UI sends `reprice` only when a caller sets it), and the warnings display (the UI contract has no warnings field for quotations yet).
