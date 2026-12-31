# F06 — Counter Sales (POS Invoicing)

## 1. Purpose
Sell at the counter quickly: pick items, price and discount them, take payment (cash, cheque, card/transfer), put any balance on a customer account, print, and update stock, receivables, commission and the ledger in one step.

## 2. Actors
Cashier (create), Manager/Owner (approvals, void), Accountant (view).

## 3. Functional requirements

### 3.1 Entry
| ID | Requirement | Pri |
|---|---|---|
| F06-FR-001 | `F2` opens a new invoice: business date today, number "NEW", salesperson = logged-in user (changeable), mechanic optional (F15), walk-in customer. | M |
| F06-FR-002 | Line entry: item (code, barcode or `F3` search); description = item description + make (editable only for non-stock items or with permission); qty (default 1); unit price = item selling price; line discount as % or amount per unit; line amount. | M |
| F06-FR-003 | While entering a line, show on-hand, selling price and bin location; with `items.view_cost`, also last cost and margin % at the entered price. | M |
| F06-FR-004 | **Price floor** (`sales.price_floor`, default last cost): for a stock item, a net unit price below the floor is refused ("Price below cost") unless the user has `sales.invoice.price_below_cost` or gets supervisor approval. | M |
| F06-FR-005 | **Negative stock**: warning per F05-FR-003. | M |
| F06-FR-006 | Non-stock / Sundry lines: typed description and price; no stock effect; posted to service/other sales income. | M |
| F06-FR-007 | Invoice discount (% or amount), spread across lines for profit and tax. Above `sales.max_invoice_discount_pct` it needs approval. | S |
| F06-FR-008 | Customer-group / mechanic discounts are applied only when `pricing.group_discounts_enabled` is on (default **off**). When on, the customer group's default discount % pre-fills line discounts. | C |
| F06-FR-009 | Totals panel: gross, line discounts, invoice discount, tax (if enabled), rounding, **net total**, item and quantity counts; with cost permission, estimated FIFO profit and margin %. | M |
| F06-FR-010 | Park (`F6`) and resume drafts; managers see all parked drafts. | S |
| F06-FR-011 | Optional vehicle number field on the invoice (for warranty and return look-up). | C |

### 3.2 Customer and payment
| ID | Requirement | Pri |
|---|---|---|
| F06-FR-020 | `F4` selects an account customer (search by code, name or phone). A walk-in sale may carry a typed name and phone. | M |
| F06-FR-021 | Quick-create customer inline (name, address, phone); code auto-generated (F10). | M |
| F06-FR-022 | Payment dialog (`F5`): one or more tenders — **Cash**, **Cheque** (bank, branch, number, date, amount; may be post-dated), **Card / bank transfer** (reference; if `sales.card_payments_enabled`), **On account** (remaining balance; account customer only). Cash given above the amount due shows change. | M |
| F06-FR-023 | Fully paid → cash sale. Any amount on account → credit sale, which needs an account customer. | M |
| F06-FR-024 | Credit check (`credit.limit_policy`, default WARN): warn when balance + new amount on account exceeds the credit limit, when the customer has overdue items, or when the customer is on hold. | M |
| F06-FR-025 | Cheque tenders create cheque records (F11). | M |

### 3.3 Posting and after
| ID | Requirement | Pri |
|---|---|---|
| F06-FR-030 | `F5` in the payment dialog posts the invoice in one transaction (§7) and returns the posted invoice. `client_request_id` prevents duplicates. | M |
| F06-FR-031 | Print right after posting with the default printer profile; copies from settings (cash 1, credit 2). Then open a new blank invoice. | M |
| F06-FR-032 | A posted invoice is read-only. Corrections go through a return (F07) or a void. | M |
| F06-FR-033 | **Void** (`sales.invoice.void`): only on the same business day, with no receipt allocated, and with a reason. Reversing entries are created; the invoice shows VOID; its number is not reused. | M |
| F06-FR-034 | Reprint (`F8`) any invoice, marked "COPY" with a reprint count. Search by number, date, customer or amount. | M |

### 3.4 Day end
| ID | Requirement | Pri |
|---|---|---|
| F06-FR-040 | Daily sales summary per day and user: cash sales, credit sales, returns, cheques, card, receipts on account, expected cash. | M |
| F06-FR-041 | Cash-up: count cash by denomination; the difference goes to "Cash over/short" after approval by a holder of `sales.cash_up.approve`. | S |

## 4. Business rules
- F06-BR-001 Net unit price = unit price − discount; line amount = round(qty × net unit, 2).
- F06-BR-002 Quantity is greater than 0. Negative quantities are returns (F07) and are refused on a sales invoice. A line with price 0 needs the reason "FREE".
- F06-BR-003 The price floor applies to stock items only.
- F06-BR-004 Cash sale ⇔ amount on account = 0. A credit sale needs an account customer.
- F06-BR-005 The invoice keeps a snapshot of customer details, item code/description, price, FIFO cost, salesperson and mechanic.
- F06-BR-006 Business date is today unless the user has back-dating rights and the period is open.
- F06-BR-007 Posting re-validates everything in the backend.

## 5. Screens and keys
**Invoice**: header (date, customer `F4`, salesperson, mechanic `Alt+M`), line grid (Item `F3`, Description, Qty, Price, Disc, Amount, On-hand), totals panel. Status bar: `F2 New · F3 Item · F4 Customer · F5 Pay/Post · F6 Park · F8 Reprint · Esc Cancel`. The mechanic field (`Alt+M`) is hidden while `modules.mechanics` is off, and the vehicle number field (`Alt+V`) while `modules.vehicles` is off (F02 §4.1). An invoice that already holds a mechanic or a vehicle number still shows it.
**Payment dialog** (Cash, Cheques, Card, On account, Change; `F5` post) · Invoice search · Invoice view (Reprint, Return, Void) · Daily summary · Cash-up.

## 6. Data
`sales_invoices` (id, number UNIQUE, business_date, status DRAFT/POSTED/VOID, customer_id NULL, customer_name, customer_address, customer_phone, salesperson_user_id, mechanic_id NULL, gross, line_discount_total, invoice_discount, tax_total, rounding, net_total, paid_total, on_account, change_given, cost_total, vehicle_no NULL, notes, printed_count, void_reason NULL, voided_by NULL, approval_id NULL, client_request_id UNIQUE)
`sales_invoice_lines` (id, invoice_id, line_no, item_id, item_code, description, qty, unit, unit_price, discount_bp, discount_amount, net_unit_price, amount, tax_code_id, tax_amount, cost_amount, stock_movement_id, approval_id NULL)
`sales_tenders` (id, invoice_id, kind CASH/CHEQUE/CARD/ON_ACCOUNT, amount, cheque_id NULL, reference, bank_id NULL, branch NULL, cheque_no NULL, cheque_date NULL)
`sales_drafts` (id, user_id, payload_json, updated_at) — not used. A draft is a DRAFT row in `sales_invoices` (§10).
`sales_invoices` also has `journal_entry_id` (set on posting) and `void_journal_entry_id` (set on void); `sales_invoice_lines` has `price_reason` (the FREE or below-cost reason).
`cash_ups` (id, business_date, user_id, expected_cash, counted_cash, difference, denominations_json, approved_by)

## 7. Posting transaction
1. Allocate the invoice number.
2. Write the header, lines and tenders.
3. Stock lines → `Inventory::issue` (SALE movements, FIFO cost on each line).
4. Cheque tenders → cheques (F11).
5. Amount on account → `ar_entries` row (SALE, positive); the open balance is the entries less `ar_allocations` (§10).
6. Mechanic set and commission enabled → commission entry (F15).
7. Tax lines (F17) if enabled.
8. Journal entry (F16):

| Debit | Credit |
|---|---|
| Cash in hand (cash − change) | Sales (by category mapping); non-stock lines → SALE.SERVICE (account 4200) |
| Cheques in hand | Service / other sales (non-stock lines) |
| Card / transfer clearing | Tax payable (if any) |
| Accounts receivable (on account) | Rounding (±) |
| Cost of sales | Inventory |

9. Audit record → commit → print. A print failure never undoes the posting.

## 8. Backend commands
`sales_invoice_new_draft`, `sales_invoice_save_draft`, `sales_invoice_list_drafts`, `sales_invoice_validate → {totals, warnings, errors}`, `sales_invoice_post(draft, acknowledged_warnings, client_request_id, approval?)`, `sales_invoice_get`, `sales_invoice_search`, `sales_invoice_void`, `sales_invoice_print`, `sales_day_summary`. `cash_up_create/post` is deferred (§10).

## 9. Acceptance criteria
- F06-AC-001 Cash invoice with 3 stock lines → 1 header, 3 lines, 3 SALE movements, 1 balanced journal entry; stock reduced.
- F06-AC-002 Total 5,000, cash 2,000, account customer → on account 3,000; customer balance +3,000.
- F06-AC-003 Walk-in with paid < total is refused: "Select an account customer for the balance".
- F06-AC-004 Price below last cost is blocked; posts after manager approval with a reason, and the approval is audited.
- F06-AC-005 Pressing `F5` twice quickly creates one invoice.
- F06-AC-006 Limit 50,000, balance 48,000, new 5,000 on account → warning, sale can proceed.
- F06-AC-007 Void after a receipt allocation is refused.
- F06-AC-008 With `pricing.group_discounts_enabled` off, a mechanic-group customer gets no automatic discount.

## 10. Implementation status (F06 counter sales, slice 12)
- Implemented: migration `0022_sales_invoicing.sql`; domain rules in `sl_domain::sales` (line pricing, price floor, tender settlement, invoice spread and rounding, discount limit, credit states); services in `sl_app::sales` (draft, validate, post, get, search, void, print, day summary); contract DTOs in `sl_contract::sales`.
- Drafts: a draft is a DRAFT invoice. The cashier sees own drafts; `sales.draft.view_all` shows all (F06-FR-010). Discard removes the draft. The `sales_drafts` table is unused.
- Approvals: price below cost (F06-FR-004), invoice discount above `sales.max_invoice_discount_pct` (F06-FR-007) and negative stock with `stock.negative_policy` BLOCK each take their own single-use approval token, bound to the invoice. The `sales.invoice.discount_above_max` permission applies an invoice discount above the limit without approval.
- Receivables: an on-account sale writes an `ar_entries` row. Credit checks (F06-FR-024) run only for on-account sales. Receipts and allocation are built in slice 13 (F10); a void after an allocation is refused with `ALLOCATED`.
- Cheques: a cheque tender writes a minimal `cheques` row (F11, status `RECEIVED`, or `PDC` when the cheque date is after the business date). Deposit, clearing and return are not built. A void with a deposited cheque is refused with `CHEQUE_DEPOSITED`.
- Void (F06-FR-033): same business day only, reason required, reverses stock, receivable and journal. The number is not reused.
- Refused post: the payment dialog says "Invoice not saved yet", lists the warnings (item code, on hand, shortfall) and moves the focus to **Accept warnings and post**. After a post, a message shows the invoice number. Tests: `ui/src/screens/f06-sales/PaymentDialog.test.ts`.
- Totals while editing: the save, check and post calls of one draft run one after another, and an answer from before the latest edit is ignored, so the net total always belongs to the lines shown.
- Item lookup: `Enter` picks from the list only when the list is for the text now in the field; otherwise it searches for that text (F06-FR-002). Codes entered quickly, as a barcode scanner does, never add the item before. Tests: `ui/src/lib/components/LookupField.test.ts`.
- Going back from payment (`Esc`): payments without an amount and cash for exactly the amount due are dropped; payment pre-fills cash for the new total when it opens again. Other typed payments stay, and an on-account payment becomes the rest of the new total. Payments are part of a check only while the payment dialog is open.
- A discount typed as a percent stays a percent when the price or quantity changes or the field is visited again.
- Resuming a draft that is already open goes to its tab (F06-FR-010). Tests: `ui/src/screens/f06-sales/invoice.state.test.ts`, `ui/e2e-real/specs/05-sales.spec.ts`.
- Reprint (F06-FR-034): `printed_count` increases; copy 2 and later are marked COPY.
- Decision: negative quantities are refused on the invoice (F06-BR-002), not treated as returns. This is recorded for owner confirmation.
- Business date: a user without `documents.backdate` posts on today's date (F06-BR-006).
- Tax: tax lines post 0 (F17 off). Commission (F15): built in slice 16; a posted invoice with a mechanic accrues the scheme commission.
- Deferred: cash-up (F06-FR-041, `cash_up_create/post`, `cash_ups`); tax lines (F17); dot-matrix layout (F19); the customer-facing "Balance to account" key (ui-guidelines, UI slice).
- Tests: `crates/sl-app/tests/sales.rs` (f06_ac_001..008, f06_br_001..007, plan_6_3_*, and the void, reprint, day summary, search, draft, permission and rollback tests). Integrity IC-1..IC-11 is checked after each posting test.
