# F11 — Cheque Management

## 1. Purpose
Track every cheque received and issued, from receipt to clearance: post-dated cheques held until due, bank deposits, clearing, returned cheques, and cheques issued to suppliers.

## 2. Actors
Cashier (records cheques at sale or receipt), Accountant/Manager (deposit, clear, return), system (due alerts).

## 3. Life cycle (received cheques)
```
RECEIVED (dated ≤ today) ─┐
PDC (dated > today) ─ due ─┤
                           ├─ deposit ─► DEPOSITED ─ clear ─► CLEARED
                           │                       └─ returned ─► RETURNED ─ re-deposit ─► DEPOSITED
                           │                                               └─ settled otherwise ─► CLOSED
                           └─ receipt reversed before deposit ─► CANCELLED
```

## 4. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F11-FR-001 | Cheques received are created from invoice tenders (F06) and receipts (F10): customer, bank, branch, cheque no., cheque date, amount, source document. Status RECEIVED or PDC depends on the date. | M |
| F11-FR-002 | Duplicate warning for the same bank + cheque no. + amount. | S |
| F11-FR-003 | **PDC register** by due date with filters (due today, overdue, next 7 days, customer). Dashboard alert for cheques due today and tomorrow. | M |
| F11-FR-004 | **Bank deposit** `DEP-`: choose due cheques (and optional cash) for a bank account; print the deposit slip. Depositing a cheque before its date needs approval. | M |
| F11-FR-005 | **Clear**: mark deposited cheques as cleared, one by one or from bank reconciliation (F16). | M |
| F11-FR-006 | **Returned cheque**: reason (insufficient funds, signature, stale, stopped, other) and optional bank charges, with or without recovery from the customer. The customer gets a new debit open item for the amount (+ charges if recovered). | M |
| F11-FR-007 | Re-deposit a returned cheque, or close it when the customer pays another way. | S |
| F11-FR-008 | **Cheques issued** (supplier payments F12, payment vouchers F16): bank account, cheque no. (next number for that account), date (may be post-dated), payee, amount. Status ISSUED → CLEARED (from reconciliation) or CANCELLED (with reason). | M |
| F11-FR-009 | Reports: PDC register, deposits, returned cheques, issued cheques, cheque history per customer or supplier. | M |

## 5. Business rules
- F11-BR-001 Only RECEIVED cheques, or PDCs on or after their date, can be deposited without approval.
- F11-BR-002 A returned cheque creates a new debit item. The original allocations stay as they are, for the audit trail.
- F11-BR-003 Each cheque belongs to exactly one tender.

## 6. Screens
Cheque list (filters by status/date/party) · PDC register · Deposit · Return dialog · Issued cheques.

## 7. Data
`cheques` (id, direction IN/OUT, status, customer_id NULL, supplier_id NULL, payee NULL, bank_id, branch, cheque_no, cheque_date, amount, source_type, source_id, bank_account_id NULL, deposit_id NULL, return_reason NULL, charges, notes)
`cheque_events` (id, cheque_id, event, business_date, at, user_id, journal_entry_id NULL, note)
`bank_deposits` (id, number, business_date, bank_account_id, cheque_total, cash_total, status)

## 8. Backend commands
`cheques_search`, `cheque_get`, `pdc_register`, `bank_deposit_create/post/print`, `cheque_clear`, `cheque_return`, `cheque_redeposit`, `cheque_close`, `cheque_issued_cancel`.

## 9. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| Cheque received | Cheques in hand | Accounts receivable / Sales (via F06, F10) |
| Deposit | Bank | Cheques in hand |
| Cheque returned | Accounts receivable | Bank |
| Bank charges | Bank charges (or Accounts receivable if recovered) | Bank |
| Cheque issued | Accounts payable / Expense | Bank |

## 10. Acceptance criteria
- F11-AC-001 A cheque dated +10 days shows in the PDC register and is not offered for deposit until due.
- F11-AC-002 Returning a deposited cheque of 15,000 creates a 15,000 debit item for the customer and lowers the bank balance.
- F11-AC-003 An issued cheque shows as uncleared in bank reconciliation until it is ticked.

## 11. Implementation status (slice 14)
- Built: migration `0024_cheques_payables.sql` (`cheques` lifecycle columns and status-by-direction checks, `cheque_events`, `bank_deposits` and `bank_deposit_cheques`). Domain rules in `sl_domain::cheques` (status steps, early-deposit test, PDC filters, return posting plan, duplicate test). Services in `sl_app::cheques`; DTOs in `sl_contract::cheques`.
- Built services: `cheques_search`, `cheque_get`, `pdc_register`, `bank_deposit_create`, `bank_deposit_post` (an early deposit needs an approval for `cheques.deposit.early`), `bank_deposit_print`, `cheque_clear`, `cheque_return` (with or without recovery from the customer), `cheque_redeposit`, `cheque_close`, `cheque_issued_cancel`. Each one posts in one transaction with its audit row.
- Issued cheques are created by supplier payments (F12-FR-020) and cancelled by reversing the payment (F12-FR-023).
- Built earlier (slice 12/13): a `cheques` row is created for each cheque tender on a counter sale (F06-FR-025) and on a receipt (F10). Status is `RECEIVED`, or `PDC` when the cheque date is after the business date. Identity fields are frozen after insert. A duplicate bank and number pair on another cheque is a warning. A void of a sale whose cheque is `DEPOSITED` is refused (`CHEQUE_DEPOSITED`).
- Not built: the `cheque_events` rows for creation (`RECEIVED`/`PDC`) on the F06 and F10 paths (only the events of slice 14 actions are recorded); bank reconciliation (`bank_reconciliation_id` exists but is not used, so issued cheques stay `ISSUED` until cleared by the cheque clear command); the cheque register and deposit screens; the deposit print layout beyond the text voucher.
- A void of a sale whose cheque is `DEPOSITED` is refused (`CHEQUE_DEPOSITED`); otherwise the cheque is set to `CANCELLED`.
