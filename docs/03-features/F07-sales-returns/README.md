# F07 — Sales Returns

## 1. Purpose
Take back returned goods, restock them at the right cost, and refund the customer or credit their account.

## 2. Actors
Cashier (create), Manager (returns without an invoice, approvals).

## 3. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F07-FR-001 | Start a return from an invoice (invoice view → Return, type the invoice number, or scan the receipt barcode/QR). Lines are pre-filled with sold qty, price and discount; the user enters the qty returned. | M |
| F07-FR-002 | Qty returned ≤ qty sold − qty already returned, per line. | M |
| F07-FR-003 | Return without an invoice needs `sales.return.without_invoice` or approval; price defaults to the current selling price; reason is mandatory. | M |
| F07-FR-004 | Condition per line: **Restock** (back into saleable stock) or **Damaged** (into stock, then written off immediately). | S |
| F07-FR-005 | Refund method: **Cash refund**, **Credit to account**, or **Exchange** (post the return, then open a new invoice with the return value as a tender). Default: same as the original invoice. | M |
| F07-FR-006 | Reason: wrong part, defective, not needed, warranty, other; plus a note. | M |
| F07-FR-007 | Mechanic commission on the original invoice is reversed in proportion (F15). | M |
| F07-FR-008 | Print a "SALES RETURN / CREDIT NOTE" showing the original invoice reference. | M |
| F07-FR-009 | Optional time limit after the invoice date (`returns.max_days`); beyond it, approval is needed. | C |

## 4. Business rules
- F07-BR-001 Return amounts are positive on the document; their effects reverse the sale.
- F07-BR-002 Restock cost = the original line's FIFO unit cost; for an unlinked return, the item's last cost.
- F07-BR-003 Revenue is reversed at the original net unit price, including its share of any invoice discount.
- F07-BR-004 A credit to account becomes a credit item on the customer account, which can then be allocated (F10).

## 5. Screens
Return entry (original invoice, customer, date, reason; grid: item, sold, already returned, return qty, price, amount, condition) · Refund dialog · Return search / view / reprint.

## 6. Data
`sales_returns` (id, number, business_date, status, original_invoice_id NULL, customer_id NULL, customer snapshot, reason, refund_method CASH/ACCOUNT/EXCHANGE, refund_amount, net_total, cost_total, exchange_invoice_id NULL, approval_id NULL)
`sales_return_lines` (id, return_id, original_line_id NULL, item_id, description, qty, unit_price, net_unit_price, amount, condition, unit_cost, stock_movement_id)

## 7. Backend commands
`sales_return_from_invoice`, `sales_return_validate`, `sales_return_post`, `sales_return_get/search/print`.

## 8. Accounting entries
| Debit | Credit |
|---|---|
| Sales returns | Cash in hand (refund) / Accounts receivable (credit to account) |
| Inventory (restock at cost) | Cost of sales |
| Stock write-off (damaged) | Inventory |
| Tax payable (if any) | |

## 9. Acceptance criteria
- F07-AC-001 Line qty 4: returning 3 is accepted; a later return of 2 is refused (max 1).
- F07-AC-002 Restock uses the original FIFO cost (Rs 329) even though the current last cost is Rs 350.
- F07-AC-003 Returning goods from a credit invoice lowers the customer balance.
- F07-AC-004 A cashier needs approval for a return without an invoice.

## 10. Implementation status (slice 13)
- Built: migration `0023_returns_receivables.sql`; domain rules in `sl_domain::returns` (quantity caps, exact partial values); services in `sl_app::sales_return` (from invoice, new draft without invoice, save draft, validate, post, get, search, print, apply exchange); contract DTOs in `sl_contract::returns`.
- Quantity: each invoice line keeps its posted returns; a draft cannot take more than the line has left (F07-FR-002, F07-AC-001). Partial values add up exactly to the line (F07-BR-003).
- Restock uses the invoice line's FIFO cost (F07-BR-002, F07-AC-002). An unlinked return uses the item's last cost. Damaged goods are restocked and written off in the same posting (F07-FR-004).
- Refund method: `CASH` (SALE.TENDER.CASH credit), `ACCOUNT` (credit item on the customer ledger, F07-BR-004, F07-AC-003), `EXCHANGE` (credit item, applied later by `sales_return_apply_exchange`).
- Approval: a return without an invoice needs `sales.return.without_invoice` or a supervisor's approval token at posting (F07-AC-004). A return older than `returns.max_days` needs the same approval.
- Number: `SR-` series. Posting is one transaction, with stock, the journal, the ledger entry and the audit row.
- Commission reversal (F07-FR-007) is built in F15 slice 16: a posted return reverses its proportional share.
- Deferred: the dot-matrix and A5 layouts (F19); the return screens (UI slice); the exchange applies only to a new invoice on account. An exchange into a cash invoice is not supported (decision needed, see the roadmap open questions).
- Tests: `crates/sl-app/tests/returns.rs` (f07_ac_001..004, f07_br_001..004, f07_fr_004..008, rollback, idempotency, permissions). IC-1..IC-12 are checked after each posting test.
