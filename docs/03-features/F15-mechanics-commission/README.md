# F15 — Mechanics & Commission

## 1. Purpose
Record which mechanic or garage brought each sale, work out their commission, and pay it.

Mechanic **discounts** (special prices for mechanics) are separate from commission. They are disabled at launch and are switched on in F02/F10 (`pricing.group_discounts_enabled`).

## 2. Actors
Cashier (tags the invoice with a mechanic), Manager/Accountant (bulk assignment, payments), Owner (commission schemes).

## 3. Functional requirements

### 3.1 Mechanic master
| ID | Requirement | Pri |
|---|---|---|
| F15-FR-001 | Fields: code (e.g. `A-01`), name, garage name, area, mobile, NIC (optional), commission scheme (optional), linked customer account (if the mechanic also buys on credit), notes, active. | M |
| F15-FR-002 | Mechanic card: attributed sales (period), commission earned, paid, balance due, invoices. | M |
| F15-FR-003 | A new mechanic (code, name, garage, mobile) can be added with `Ins` on the mechanics list, and from the mechanic picker on the invoice, which then selects it. Needs `mechanics.manage`. | M |

### 3.2 Attribution
| ID | Requirement | Pri |
|---|---|---|
| F15-FR-010 | Mechanic field on the invoice (`Alt+M`; search by code, name or mobile). Optional unless `sales.require_mechanic` is set. | M |
| F15-FR-011 | Bulk assignment: filter invoices by date range (optionally unassigned only) and set or change the mechanic. Allowed until commission on that invoice is paid. Audited. | M |
| F15-FR-012 | Quotations carry the mechanic; conversion keeps it. | S |

### 3.3 Commission
| ID | Requirement | Pri |
|---|---|---|
| F15-FR-020 | The commission module is on/off with `commission.enabled` (default on). A mechanic without a scheme earns nothing. | M |
| F15-FR-021 | Scheme types: **Flat %** of invoice net (before tax); **By category/make %** (rules with a default %); **Fixed amount per item**; **Tiered monthly** (sales bands with % or fixed amounts, settled at month end). Tiered bands are marginal, and a band's fixed amount is added once the month is above its start (see F15-BR-004). | M (flat, category) / S (fixed, tiered) |
| F15-FR-022 | Commission base: net sales (default) or gross profit; non-stock lines excluded unless the scheme includes them. | S |
| F15-FR-023 | Posting an invoice with a mechanic creates a commission entry (Pending). A return creates a proportional negative entry; reassignment reverses the old entry and creates a new one; a void reverses it. | M |
| F15-FR-024 | Commission becomes **Payable** when the invoice is fully paid (setting per scheme: at posting / at full payment; default full payment). | M |
| F15-FR-025 | Month-end tier settlement posts any adjustment entries. The settlement is run per mechanic and month, once the month has ended (`commission_tier_settle`). | S |

### 3.4 Payment
| ID | Requirement | Pri |
|---|---|---|
| F15-FR-030 | Commission payment `CP-`: select a mechanic, tick payable entries (or all), pay by cash, cheque or transfer, or set off against the mechanic's customer account. Print a voucher. A payment can be reversed (`commission_payment_reverse`) with a reason. | M |
| F15-FR-031 | Commission statement per mechanic and period: invoices, base, rate, commission, paid, balance. | M |
| F15-FR-032 | Commission summary for all mechanics: sales attributed, earned, paid, outstanding. | M |

## 4. Business rules
- F15-BR-001 The salesperson is a staff user (F01); the mechanic is an external party. They are separate fields.
- F15-BR-002 Commission is rounded to cents per invoice.
- F15-BR-003 Paid entries cannot be reassigned. A return after payment creates a negative entry that is deducted from the next payment. A payment reversal is the one exception: it makes its entries payable again (they are released, not edited). A reversal is refused when the payment's cheque has cleared, when the set-off credit has been applied to invoices, and when the payment is already reversed.
- F15-BR-004 Tiered schemes are measured per mechanic and calendar month on the attributed net sales (the sale and return rows dated in the month). Each posted invoice earns a provisional amount at the rate of the band that the month's running total sits in after the invoice. The month-end settlement computes the tier total of the month (each band's rate on the part of the month inside the band, plus each band's fixed amount once the month is above its start), subtracts what the month's entries already carry, and posts one `TIER_ADJUST` entry for the difference, dated on the settlement day. A settlement with no change posts nothing, so re-running it is safe. A tiered scheme takes the sales base only, with no non-stock switch, no rules and no default rate.
- F15-BR-005 A set-off credits the mechanic's customer account with an AR credit item (`COMMISSION_SETOFF`). The credit is not allocated automatically; it is applied to invoices with the usual credit application (F10-FR-025). A reversal of a set-off posts a debit item (`COMMISSION_SETOFF_VOID`) allocated against that credit.
- F15-BR-006 While `modules.mechanics` is off, a new mechanic is refused (`VALIDATION`, field `modules.mechanics`, code `MODULE_DISABLED`), and `sales.require_mechanic` has no effect. Existing mechanics and their commission history are kept. The screens and the invoice field are hidden (F02 §4.1). `commission.enabled` stays a separate setting (F15-FR-020).

## 5. Screens
Mechanic list / edit / card · Commission schemes · Bulk assignment · Commission payment · Statements and reports.

| Screen | Keys |
|---|---|
| Mechanic list | `Ins` new, `Enter` open, `Alt+C` commission schemes, `F5` refresh |
| Mechanic card | `Alt+E` edit (needs `mechanics.manage`), `Alt+T` settle a month, `Alt+P` pay, `Alt+V` reverse the latest payment, `Esc` back |
| Commission schemes | `Ins` new; an Edit button on each row (needs `commission.schemes`) |

The scheme dialog creates flat % schemes: name, rate, base, when the commission is payable, and whether non-stock lines count. On a scheme of another type it changes the name, when the commission is payable, the non-stock switch and the active switch; its rules and bands are kept.

## 6. Data
`mechanics` (id, code UNIQUE, name, garage_name, area, mobile, nic, scheme_id NULL, customer_id NULL, notes, is_active)
`commission_schemes` (id, name, type FLAT/CATEGORY/FIXED_PER_ITEM/TIERED, base SALES/GROSS_PROFIT, include_non_stock, payable_on POSTING/FULL_PAYMENT, default_rate_bp)
`commission_rules` (scheme_id, category_id NULL, make_id NULL, item_id NULL, rate_bp, fixed_amount)
`commission_tiers` (scheme_id, from_amount, to_amount NULL, rate_bp, fixed_amount). A tiered scheme's bands form one ladder: the first starts at 0, each starts where the previous ends, and only the last is open.
`commission_entries` (id, mechanic_id, scheme_id, invoice_id NULL, kind ACCRUAL/RETURN/VOID/REASSIGN_OUT/REASSIGN_IN/TIER_ADJUST, source_type SALE/SALE_RETURN/SALE_VOID/SALE_REASSIGN/TIER_SETTLEMENT, source_id, doc_no, business_date, tier_month NULL (`YYYY-MM`, set on TIER_ADJUST rows), base_amount, amount, status PENDING/PAYABLE/PAID, payment_id NULL, paid_at, journal_entry_id). Reversals are new rows of a reversing kind; PAID is final, except that a payment reversal releases its entries to PAYABLE (the reversal lists them).
`commission_payments` (id, number CP-, business_date, mechanic_id, amount, method CASH/BANK_TRANSFER/CHEQUE/SETOFF, cash_account_id NULL, bank_account_id NULL, cheque_id NULL, entry_count, journal_entry_id, client_request_id UNIQUE, printed_count). Append-only.
`commission_payment_reversals` (id, payment_id UNIQUE, business_date, reason, journal_entry_id, client_request_id UNIQUE) and `commission_payment_reversal_entries` (reversal_id, entry_id UNIQUE): one reversal per payment, append-only.
`ar_entries` gain doc types `COMMISSION_SETOFF` (a credit item, the set-off, doc id = payment) and `COMMISSION_SETOFF_VOID` (the debit a reversal posts, doc id = reversal). Migration `0035_commission_tiers_setoff.sql`.

## 7. Backend commands
`mechanics_search/get/create/update/deactivate/card`, `commission_schemes_*` (the schemes carry their `tiers`), `mechanics_bulk_assign`, `commission_payable`, `commission_payment_post/print/reverse`, `commission_tier_settle`, `commission_statement`, `commission_summary`.

## 8. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| Commission earned | Commission expense | Commission payable |
| Commission reversed | Commission payable | Commission expense |
| Payment | Commission payable | Cash / Bank / Accounts receivable (set-off, party: customer) |
| Set-off | Commission payable | Accounts receivable (customer), with the `COMMISSION_SETOFF` credit item |
| Payment reversal | Cash / Bank / Accounts receivable (set-off) | Commission payable (the payment's journal, reversed) |
| Tier settlement (month end) | Commission expense (when the adjustment is positive) or commission payable | the other side; one `TIER_ADJUST` entry |

## 9. Acceptance criteria
- F15-AC-001 Flat 5 % scheme; invoice net 10,000 with mechanic A-01 → entry of 500, Pending; expense 500.
- F15-AC-002 Return of 2,000 from that invoice → entry of −100.
- F15-AC-003 Credit invoice with payable at full payment → entry becomes Payable after the receipt settles the invoice.
- F15-AC-004 Paying all payable entries for A-01 → voucher `CP-000001`; entries marked Paid.
- F15-AC-005 A mechanic without a scheme → no commission entry.
- F15-AC-006 A tiered scheme with bands of 0–Rs 10,000 at 2 % and above at 4 % plus a Rs 50 bonus: three Rs 4,000 sales in a month give provisional entries of 80, 80 and 160; the month-end settlement posts +10 so the month totals Rs 330.
- F15-AC-007 Reversing a payment of Rs 5 makes its entry payable again, restores the commission payable (2200) and the statement balance, and a second payment takes the next `CP-` number.
- F15-AC-008 A set-off of Rs 5 against the mechanic's customer account lowers the customer's balance by Rs 5, moves 2200 and the receivables control (1200) together, and marks the entry paid; the reversal puts the balance back.
- F15-AC-009 With `modules.mechanics` off and `sales.require_mechanic` on, an invoice without a mechanic posts, and a new mechanic is refused with `MODULE_DISABLED`.

## 10. Implementation status (slices 16 and 18)
- Built (slice 16): migration `0026_commission.sql` (scheme columns, `commission_rules`, `commission_entries` with the append-only and status triggers, `commission_payments`, `cheques` source `COMMISSION_PAYMENT`, the posted-invoice rule that allows a mechanic change only while no entry is PAID, the owner-only `commission.schemes` permission, and built-in voucher layouts). The `CP-` series is seeded in `0002`. Domain rules in `sl_domain::commission`; services in `sl_app::commission`; DTOs in `sl_contract::commission`.
- Accrual: a posted invoice with a mechanic earns the scheme commission on the net (SALES) or net less FIFO cost (GROSS_PROFIT). FULL_PAYMENT entries stay PENDING until the invoice is settled (the sync runs after receipts and credit application). Each commission row is posted to the GL at accrual (Dr 5300 / Cr 2200, party MECHANIC). Zero amounts create no entry. Commission is rounded once per invoice.
- Returns reverse a cumulative proportional share, so the last return reverses exactly the remainder. A void reverses the whole commission and is refused once any entry is PAID (`COMMISSION_PAID`). Reassignment (single or bulk, `mechanics_bulk_assign`) is refused for an invoice with a PAID entry and skips those invoices in bulk.
- Payments (`commission_payment_post`): select payable entries (or all), issue `CP-` numbers, pay in cash, bank transfer or cheque (a cheque is issued to the mechanic, source `COMMISSION_PAYMENT`). The GL posts Dr 2200 / Cr cash or bank. Printing a voucher uses DocType `COMMISSION_PAYMENT`.
- Statements and summary report period earned, paid and balance due; the mechanic card shows the same figures.
- IC-7: the commission control account (2200 with control kind COMMISSION) equals the sum of non-PAID commission entries. The check is in `sl_infra_sqlite::integrity`.
- Built (slice 18):
  - Tiered schemes (F15-BR-004): bands are a validated ladder (`commission_tiers`, saved with the scheme). Each invoice earns a provisional amount at the band of the running month total. `commission_tier_settle` (permission `commission.pay`, needs `client_request_id` and a `YYYY-MM` month that has ended) posts the `TIER_ADJUST` true-up for the mechanic's tiered scheme; the statement, summary and payable totals include it. An adjustment waits while a sale of its month is still pending (FULL_PAYMENT), and becomes payable when the sales settle. The UI holds the settle action on the mechanic card.
  - Set-off (F15-BR-005): `commission_payment_post` with method `SETOFF` credits the mechanic's linked customer account with a `COMMISSION_SETOFF` credit item, posts Dr 2200 / Cr 1200 (party customer) and marks the entries paid. A mechanic without a linked customer is refused (`NO_CUSTOMER_ACCOUNT`).
  - Payment reversal (F15-BR-003, `commission_payment_reverse`, permission `commission.pay`, needs a reason of up to 200 characters): reverses the payment's journal (`ledger::reverse_entry`), releases its entries to PAYABLE through the reversal record, cancels an issued cheque, and posts the `COMMISSION_SETOFF_VOID` debit for a set-off (allocated against its credit). Refused: `ALREADY_REVERSED`, `CHEQUE_CLEARED`, `SETOFF_APPLIED`; a closed period refuses the whole reversal (no partial rows).
- Mechanic card actions (slice 18, UI): `Alt+T` settles a month (`mechanics_tier_settle`, the month is typed as `YYYY-MM`), `Alt+P` pays every payable entry in cash, by bank transfer or by set-off (`mechanics_pay`), and `Alt+V` reverses the latest payment on the card with a reason (`mechanics_payment_reverse`). The card lists the commission statement's entries, newest first, with their kind (`mech.kind.*`) and tier month. Esc closes an open action form before it leaves the card.
- Deferred (known gaps, decide with the owner):
  - a bounced sale cheque does not reverse the commission it earned;
  - the set-off credit is not applied to invoices automatically (apply it with the usual credit application, F10-FR-025);
  - a payment reversal is dated today (no back-dating), and a tier settlement is dated on the settlement day;
  - tiered schemes do not split by category, make or item, and their base is the net sales only (GROSS_PROFIT is refused);
  - the scheme editor creates flat % schemes only (rules, fixed amounts and bands have no screen), and cheque payments are not in the UI (the card pays in cash, bank transfer or set-off);
  - the card reverses the latest payment shown on it: the payments list and the `CP-` number of an older payment are not shown;
  - the demo mode (mock transport) has no handlers for the three new commands, so they answer "not available yet" there.
