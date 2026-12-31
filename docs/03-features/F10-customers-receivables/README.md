# F10 — Customers & Receivables

## 1. Purpose
Maintain customer accounts, know exactly what each customer owes for which invoice, take payments, issue credit and debit notes, and produce statements and ageing.

## 2. Actors
Cashier (create customers, take receipts), Accountant/Manager (notes, statements, ageing), Owner.

## 3. Functional requirements

### 3.1 Customer master
| ID | Requirement | Pri |
|---|---|---|
| F10-FR-001 | Fields: code (auto: first letter of name + 4-digit sequence, e.g. `A0001`; editable), name, address (3 lines), city, contact person, mobile, phone, email, NIC / business reg. no. (optional), customer group, credit limit, credit days, on-hold flag, notes. | M |
| F10-FR-002 | Customer groups (Retail, Mechanic/Garage, Trade, Other) with an optional default discount %. The discount takes effect only when `pricing.group_discounts_enabled` is on (default off). | M |
| F10-FR-003 | Duplicate warning on the same mobile number or a very similar name. | S |
| F10-FR-004 | Customer card: balance, overdue, credit available, last invoice, last receipt, open items, cheques held, ledger, items bought. | M |
| F10-FR-005 | A customer cannot be deactivated with a non-zero balance (an advance counts) or a cheque still held (received or post-dated, not deposited). Refused with `CONFLICT`. | M |
| F10-FR-006 | Credit limit, credit days and the on-hold flag are credit terms: never negative, and set only by a user with `customers.edit`. A user who may only create customers (`customers.create`) creates them with no credit and not on hold. | M |
| F10-FR-007 | Customers for a new shop can be loaded from a CSV file on the masters import screen (F22-FR-010). The file holds no balances; opening balances are entered as in F10-BR-006. | S |

### 3.2 Receivables ledger
| ID | Requirement | Pri |
|---|---|---|
| F10-FR-010 | Debit open items come from: credit invoices (F06), debit notes, returned cheques (F11), opening balances. Credit items come from: returns credited to account (F07), unallocated receipts (advances), credit notes, opening credits. | M |
| F10-FR-011 | **Allocation** links credits to debit items. Open amount = original − allocations. Status (open / partly paid / settled) is derived. | M |
| F10-FR-012 | Customer ledger: one entry per posted document, with a running balance. Balance = Σ open items = receivables control account. | M |

### 3.3 Receipts
| ID | Requirement | Pri |
|---|---|---|
| F10-FR-020 | Receipt: date, customer, number `RC-`, tenders (cash; cheques with bank, branch, number, date, amount; card/transfer with reference). | M |
| F10-FR-021 | Allocation grid lists open items, oldest first (date, reference, original, open, age in days). The user ticks items or enters amounts, or uses **Auto-allocate** (oldest first). Any remainder becomes an advance (credit item). | M |
| F10-FR-022 | Allocations + advance must equal the tender total exactly. | M |
| F10-FR-023 | Optional settlement discount per allocation (permission) → "Discount allowed". | S |
| F10-FR-024 | Print the receipt (thermal / A5) listing its allocations. | M |
| F10-FR-025 | "Apply credits": allocate existing advances and credit notes to invoices. | M |
| F10-FR-026 | Reverse a receipt (permission, reason). Not allowed after any of its cheques has been deposited — use a cheque return instead. | M |

### 3.4 Credit and debit notes
| ID | Requirement | Pri |
|---|---|---|
| F10-FR-030 | Customer credit note (`CN-`) / debit note (`DN-`): lines with description, amount and GL account (e.g. Discount allowed, Bad debts, Other income); reason. Needs `receivables.adjust`. | M |
| F10-FR-031 | Bulk write-off of small balances (≤ threshold) to Bad debts. | S |

### 3.5 Statements and reports
| ID | Requirement | Pri |
|---|---|---|
| F10-FR-040 | Statement for a date range: opening balance, transactions, closing balance and ageing summary. Print or PDF; batch run for all customers with a balance. | M |
| F10-FR-041 | Ageing (summary and detail) as at a date, using the buckets from `ageing.buckets`, by due date or invoice date. | M |
| F10-FR-042 | Customer balances, open items, receipts register, overdue follow-up list with phone numbers. | M |

## 4. Business rules
- F10-BR-001 Balance = Σ debits − Σ credits = Σ open amounts.
- F10-BR-002 Due date = document date + customer credit days (default `credit.default_days`).
- F10-BR-003 An allocation cannot exceed the open amount on either side, and only links items of the same customer.
- F10-BR-004 Credit check (used by F06): limit > 0 and balance + new amount > limit; any item overdue; or customer on hold.
- F10-BR-005 Walk-in sales never create receivables.
- F10-BR-006 The opening balance of a customer in a new shop is a debit note to account 3900 "Opening balance equity". An opening credit is a credit note to the same account. The receivables ledger and the control account stay equal (IC-3).

## 5. Screens
Customer list · Customer edit · Customer card · Receipt (tenders + allocation) · Apply credits · Credit/debit note · Statement wizard · Ageing.

| Screen | Keys |
|---|---|
| Customer list (shows each balance) | `↑` `↓` move, `Enter` open, `Ins` new, `Alt+W` write off, `F5` refresh, `F8` print |
| Customer card | `Alt+R` receipt, `Alt+N` note, `Alt+E` edit, `F5` refresh |

- Deactivate is a button in the edit dialog and asks for confirmation.
- The card shows the last receipt with Print and Reverse. Reverse needs `receivables.receipt.reverse` and a reason. An older receipt cannot be printed or reversed from the card.
- The receipt dialog takes one tender (cash, cheque or card) and allocates it to the oldest items first. It shows the allocation before posting.
- A note is dated on the day it is posted; the dialog has no date field.

## 6. Data
`customers` (id, code UNIQUE, name, address1..3, city, contact_person, mobile, phone, email, nic_br_no, group_id, credit_limit, credit_days, on_hold, notes, is_active)
`customer_groups` (id, code, name, default_discount_bp)
`ar_open_items` (id, customer_id, doc_type, doc_id, doc_no, doc_date, due_date, original_amount (+ debit / − credit), open_amount, status)
`ar_allocations` (id, debit_item_id, credit_item_id, amount, source_type, source_id, allocated_at, reversed_by NULL)
`ar_entries` (id, customer_id, business_date, doc_type, doc_id, doc_no, description, debit, credit)
`receipts` (id, number, business_date, customer_id, total, advance_amount, settlement_discount, status, notes)
`receipt_tenders` (receipt_id, kind, amount, cheque_id NULL, reference)
`customer_notes` (id, number, kind CREDIT/DEBIT, business_date, customer_id, reason, total) · `customer_note_lines` (note_id, description, amount, gl_account_id)

## 7. Backend commands
`customers_search/get/create/update/deactivate/card`, `customer_groups_*`, `ar_open_items`, `ar_ledger`, `receipt_validate/post/reverse/get/print`, `ar_apply_credits`, `customer_note_post`, `ar_statement`, `ar_ageing`, `ar_balances`.

## 8. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| Receipt in cash | Cash in hand | Accounts receivable |
| Receipt by cheque | Cheques in hand | Accounts receivable |
| Receipt by card/transfer | Card/transfer clearing or Bank | Accounts receivable |
| Settlement discount | Discount allowed | Accounts receivable |
| Debit note | Accounts receivable | Chosen account |
| Credit note / write-off | Chosen account | Accounts receivable |

## 9. Acceptance criteria
- F10-AC-001 Receipt of 10,000 auto-allocated against invoices of 6,000 and 7,000 → first settled, second has 3,000 open.
- F10-AC-002 Receipt of 10,000 with only 4,000 open → 6,000 advance; balance −6,000.
- F10-AC-003 Statement: opening + debits − credits = closing, and matches the ledger.
- F10-AC-004 Ageing total = Σ customer balances = receivables control account.
- F10-AC-005 Reversing a receipt whose cheque has been deposited is refused.
- F10-AC-006 A debit note of 5,000 to account 3900 on a new customer → balance 5,000, receivables control +5,000, account 3900 credited 5,000.

## 10. Implementation status (slice 13)
- Built: migration `0023_returns_receivables.sql` (see [data model §6](../../02-architecture/data-model-overview.md)); domain rules in `sl_domain::receivables` (open status, auto-allocation, advance, due date, ageing buckets); services in `sl_app::receivables`; contract DTOs in `sl_contract::receivables`.
- Ledger: `ar_entries` holds one item per document (SALE, SALE_RETURN, RECEIPT, RECEIPT_VOID). `ar_allocations` links a debit item to a credit item of the same customer. The open amount is derived (F10-FR-011), so `ar_open_items` is a derived view, not a table.
- Receipts (F10-FR-020..026): `receipt_validate`, `receipt_post` (number `RC-`, tenders, cheques as `RECEIVED` or `PDC`, the credit item, allocations, journal), `receipt_get`, `receipt_print`, `receipt_reverse`. Auto-allocation applies the total tender oldest first (F10-FR-021). The advance is the rest.
- Settlement discount needs `receivables.receipt.discount` and posts `DISCOUNT.ALLOWED` (F10-FR-023).
- Reversal (F10-FR-026, F10-AC-005) needs `receivables.receipt.reverse`. It is refused once a cheque of the receipt is deposited. Otherwise it reverses the journal, the allocations, and the cheques (cancelled).
- Apply credits (F10-FR-025): `ar_apply_credits`, with or without explicit allocations.
- Ledger and reports: `ar_open_items`, `ar_ledger`, `ar_statement` (opening + debits − credits = closing, F10-AC-003), `ar_ageing` (column totals = balances = control account, F10-AC-004), `ar_balances`.
- Credit check (F10-BR-004) reads the balance from `ar_entries`, so a receipt lowers the balance used by the next sale.
- Customer notes (F10-FR-030): `customer_note_post` posts `CN-` (credit) and `DN-` (debit) notes. Needs `receivables.adjust`; idempotent on `client_request_id`. A credit note settles the invoices its lines name (`debit_entry_id`), then the open items oldest first; the rest stays on account as an advance. A debit note opens a receivable with the customer's credit days. Journal: a credit note debits the chosen GL account and credits `CUSTOMER_NOTE.AR` (the AR control); a debit note does the reverse. Tables `customer_notes` and `customer_note_lines` (migration `0036_customer_notes_write_off.sql`) are append-only. A note is corrected by a new note, not reversed.
- Bulk write-off (F10-FR-031): `ar_write_off` writes off every customer with 0 < balance ≤ threshold (or the listed customers). Needs `receivables.write_off` (owner, manager). `dry_run` previews the rows and posts nothing. Posting makes one `WRITE_OFF` credit note per customer, debiting Bad debts, and settles that customer's open items oldest first. Each customer's note is idempotent on the request id and the customer.
- Customer card (F10-FR-004): `customers_card` returns the balance, overdue, credit available, open items, the last 100 ledger lines, cheques held (received or post-dated), items bought (last 20), and the last invoice and receipt. Needs `receivables.receipt` or `receivables.adjust`.
- Screens: the customer card has Note (Alt+N) and the customer list has Write off (Alt+W); both dialogs are keyboard-first and the write-off dialog needs a preview before it posts.
- Deferred: the allocation grid and several tenders on one receipt in the screen (the commands accept both); statements and ageing as print or PDF, and the batch run (F10-FR-040); the overdue follow-up list with phone numbers (F10-FR-042); reversal of a customer note (a correcting note is posted instead). Cheque deposit, clearing and return are in F11.
- Decisions needed: see the roadmap open questions.
- Tests: `crates/sl-app/tests/receivables.rs` (f10_ac_001..005, f10_br_001..005, f10_fr_022..026, the IC-3 and IC-12 negative tests, rollback, idempotency, permissions) and `crates/sl-app/tests/notes_write_off.rs` (F10-FR-030 notes and F10-FR-031 write-off: CN-/DN- numbering, GL and AR postings, allocations, threshold and preview, permissions, idempotency). IC-1..IC-12 are checked after each posting test.
