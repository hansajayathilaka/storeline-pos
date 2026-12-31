# F12 — Suppliers & Payables

## 1. Purpose
Maintain supplier accounts, know what is owed for each supplier invoice, pay suppliers, record supplier credits and see what is due.

## 2. Actors
Accountant, Manager, Owner; Storekeeper (creates suppliers while receiving goods).

## 3. Functional requirements

### 3.1 Supplier master
| ID | Requirement | Pri |
|---|---|---|
| F12-FR-001 | Fields: code, name, address (3 lines), city, contact person, mobile, phone, email, payment terms (days), bank name and account no. (for transfers), notes, active. | M |
| F12-FR-002 | Supplier card: balance, overdue, open invoices, last GRN, last payment, items supplied, ledger. | M |
| F12-FR-003 | Duplicate warning on name or phone. | S |
| F12-FR-004 | Suppliers for a new shop can be loaded from a CSV file on the masters import screen (F22-FR-010). The file holds no balances; opening balances are entered as in F12-BR-004. | S |

### 3.2 Payables ledger
| ID | Requirement | Pri |
|---|---|---|
| F12-FR-010 | Credit open items (owed to the supplier) come from GRNs on credit (F13), supplier bills for non-stock costs (transport, services; lines with expense accounts), and opening balances. Debit items come from purchase returns (F13), advances paid and supplier credit notes. | M |
| F12-FR-011 | Allocation works the same way as receivables (F10). Supplier balance = Σ open items = payables control account. | M |
| F12-FR-012 | A supplier invoice number must be unique per supplier (warning). | M |

### 3.3 Payments
| ID | Requirement | Pri |
|---|---|---|
| F12-FR-020 | Supplier payment `SP-`: date, supplier, method (cash from a cash account; cheque from a bank account, which creates an issued cheque in F11; bank transfer), amount, allocation grid (oldest first, auto-allocate). Any unallocated remainder becomes an advance. | M |
| F12-FR-021 | Paying more than the balance needs confirmation (it becomes an advance). | M |
| F12-FR-022 | Print a payment voucher with its allocations and signature lines. | M |
| F12-FR-023 | Reverse a payment (permission, reason): unallocates it and cancels the issued cheque if not yet cleared. | M |
| F12-FR-024 | Payment proposal: invoices due by a chosen date, with suggested amounts. | S |

### 3.4 Supplier credit and debit notes
| ID | Requirement | Pri |
|---|---|---|
| F12-FR-030 | Supplier credit note `SCN-` (e.g. discount given by the supplier, price correction): choose the invoices it applies to and enter a % or an amount for each; it is allocated to those invoices. Default account: Discount received. | M |
| F12-FR-031 | Supplier debit note `SDN-` with GL account and reason. | M |

### 3.5 Reports
Supplier balances · overdue · outstanding invoices · ageing · supplier statement/ledger · payments register · purchases by supplier (F13) · payment proposal.

## 4. Business rules
- F12-BR-001 A positive balance means the shop owes the supplier.
- F12-BR-002 Due date = supplier invoice date + supplier terms (default `payables.default_terms_days`).
- F12-BR-003 Allocations only link items of the same supplier.
- F12-BR-004 The opening balance owed to a supplier in a new shop is a supplier bill to account 3900 "Opening balance equity", one bill per open invoice or one for the total. An opening advance is a supplier credit note to the same account. The payables ledger and the control account stay equal (IC-4).

## 5. Screens
Supplier list / edit / card · Supplier bill · Supplier payment · Credit/debit note · Reports.

| Screen | Keys |
|---|---|
| Supplier list (shows each balance) | `↑` `↓` `Home` `End` move, `Enter` open, `Ins` new, `F5` refresh |
| Supplier card | `Alt+P` payment, `Alt+B` bill, `Alt+N` note, `Alt+E` edit, `Alt+T` tax status (when tax is on), `F5` refresh |

- **Edit:** the code is fixed once the supplier exists. The dialog has an active switch.
- **Bill** (needs `payables.adjust`): supplier invoice no., amount, description, GL account, date, due date (empty = supplier terms) and notes. The dialog takes one line. Control, cash and bank accounts are not listed.
- **Payment** (needs `payables.payment`): amount (starts at the balance), method (cash, cheque or bank transfer), account, cheque number and date, date and notes. A tick confirms an advance. It pays the oldest items first, and the voucher opens for printing after posting.
- The card shows the last payment with Print and Reverse. Reverse needs a reason. An older payment cannot be printed or reversed from the card.

## 6. Data
`suppliers` (id, code UNIQUE, name, short_name, address1..3, city, contact_person, mobile, phone, email, terms_days, bank_name, bank_account_no, notes, is_active). `short_name` is shown on price-tag line 3 (F14) and defaults to the first 8 characters of the code.
`ap_entries` (id, supplier_id, business_date, due_date (owed items only), doc_type, doc_id, doc_no, supplier_invoice_no, amount (+ owed / − settling), created_at, created_by). Open items are derived: open amount = amount − Σ owed-side allocations + Σ settle-side allocations. `ap_allocations` (owed_entry_id, settle_entry_id, amount, source_type, source_id, business_date, allocated_at, allocated_by) — same structure as the receivables ledger (F10).
`supplier_payments` (id, number, business_date, supplier_id, method, cash_account_id NULL, bank_account_id NULL, cheque_id NULL, amount, advance_amount, status, notes)
`supplier_bills` (id, number, supplier_id, supplier_invoice_no, business_date, due_date, total) · `supplier_bill_lines` (bill_id, description, gl_account_id, amount, tax_code_id)
`supplier_notes` (id, number, kind CREDIT/DEBIT, business_date, supplier_id, reason, total) · `supplier_note_lines` (note_id, ap_open_item_id NULL, description, amount, gl_account_id)

## 7. Backend commands
`suppliers_search/get/create/update/deactivate/card`, `ap_open_items`, `ap_ledger`, `supplier_bill_post`, `supplier_payment_validate/post/reverse/print`, `supplier_note_post`, `ap_ageing`, `ap_balances`, `ap_payment_proposal`.

## 8. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| GRN on credit (F13) | Inventory | Accounts payable |
| Supplier bill | Expense account(s) | Accounts payable |
| Cash payment | Accounts payable | Cash |
| Cheque / transfer payment | Accounts payable | Bank |
| Supplier credit note | Accounts payable | Discount received / chosen account |
| Purchase return (F13) | Accounts payable | Inventory (± variance) |

## 9. Acceptance criteria
- F12-AC-001 GRN of 50,000 from a supplier on 30-day terms → payable due in 30 days; balance +50,000.
- F12-AC-002 Cheque payment of 30,000 allocated to it → 20,000 open; issued cheque recorded; bank credited in the ledger.
- F12-AC-003 Supplier credit note of 5 % on 20,000 → 1,000 allocated; 19,000 open; Discount received 1,000.
- F12-AC-004 A supplier bill of 8,000 to account 3900 on a new supplier → balance 8,000, payables control +8,000, account 3900 debited 8,000.

## 10. Implementation status (slice 14)
- Built: migration `0024_cheques_payables.sql` (`ap_entries.due_date`, `ap_allocations` owed/settle links, `supplier_payments`, `supplier_bills`, `supplier_notes` and their lines). Domain rules in `sl_domain::payables` (due date, open amount, oldest-first allocation, ageing buckets, percentages). Services in `sl_app::payables`; DTOs in `sl_contract::payables`.
- Built services: `ap_open_items`, `ap_ledger`, `ap_ageing`, `ap_balances`, `ap_payment_proposal`, `supplier_payment_validate`, `supplier_payment_post` (cash, cheque or bank transfer), `supplier_payment_reverse`, `supplier_payment_print`, `supplier_bill_post`, `supplier_note_post` (credit notes allocate to the invoices they name; debit notes are owed items).
- Allocation model: an allocation links one owed item (positive) to one settling item (negative) of the same supplier; open amount = amount − Σ owed-side + Σ settle-side. Reversals add negative allocation rows and never edit history.
- IC-4 is Σ `ap_entries.amount` = the payables control account. IC-8 covers the SB, SP, DEP, SCN and SDN series.
- Supplier notes (F12-FR-030/031): `supplier_note_post` posts `SCN-` and `SDN-` notes, with the `payables.adjust` permission and idempotency on `client_request_id`. A credit note takes each line either as an amount or as a percentage of a chosen open invoice (basis points), and defaults to Discount received when no invoice is given. Journal: a credit note debits AP and credits the chosen account; a debit note debits the chosen account and credits AP.
- Supplier card (F12-FR-002): `suppliers_card` returns the balance, overdue (due date passed, reversed GRNs excluded), open items, the ledger (last 100 lines), the last GRN and payment, and items supplied (last 20). Needs `payables.payment` or `payables.adjust`.
- Screens: supplier list, card, edit, bill, payment and note are built (§5).
- Tests: `crates/sl-app/tests/payables.rs` (f12_ac_001..003, f12_fr_020..023, f12_fr_030..031, f12_fr_002, f12_br_idempotent_payment_post_posts_once); the supplier card balance is checked against the AP control (IC-4) and the live run is in [dev-environment](../../04-plan/dev-environment.md).
- Payment proposal (F12-FR-024): `ap_payment_proposal` and the `payment_proposal` report list the owed items due by the chosen date, oldest due date first, each with its open amount as the suggestion. The proposal creates no payment; the payment is entered through `supplier_payment_post`. Checked in slice 18 with no change.
- Deferred: settlement discount on a payment (the discount is taken with a credit note only); bank transfer payments have no separate reference screen; the allocation grid on the payment screen and several lines on the bill screen (the commands accept both); payment proposal does not create payments; the reversal of a supplier note is not built (a correcting note is posted instead).
