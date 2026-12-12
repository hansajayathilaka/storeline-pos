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
| F15-FR-021 | Scheme types: **Flat %** of invoice net (before tax); **By category/make %** (rules with a default %); **Fixed amount per item**; **Tiered monthly** (sales bands with % or fixed amounts, settled at month end). | M (flat, category) / S (fixed, tiered) |
| F15-FR-022 | Commission base: net sales (default) or gross profit; non-stock lines excluded unless the scheme includes them. | S |
| F15-FR-023 | Posting an invoice with a mechanic creates a commission entry (Pending). A return creates a proportional negative entry; reassignment reverses the old entry and creates a new one; a void reverses it. | M |
| F15-FR-024 | Commission becomes **Payable** when the invoice is fully paid (setting per scheme: at posting / at full payment; default full payment). | M |
| F15-FR-025 | Month-end tier settlement posts any adjustment entries. | S |

### 3.4 Payment
| ID | Requirement | Pri |
|---|---|---|
| F15-FR-030 | Commission payment `CP-`: select a mechanic, tick payable entries (or all), pay by cash, cheque or transfer, or set off against the mechanic's customer account. Print a voucher. | M |
| F15-FR-031 | Commission statement per mechanic and period: invoices, base, rate, commission, paid, balance. | M |
| F15-FR-032 | Commission summary for all mechanics: sales attributed, earned, paid, outstanding. | M |

## 4. Business rules
- F15-BR-001 The salesperson is a staff user (F01); the mechanic is an external party. They are separate fields.
- F15-BR-002 Commission is rounded to cents per invoice.
- F15-BR-003 Paid entries cannot be reassigned. A return after payment creates a negative entry that is deducted from the next payment.

## 5. Screens
Mechanic list / edit / card · Commission schemes · Bulk assignment · Commission payment · Statements and reports.

## 6. Data
`mechanics` (id, code UNIQUE, name, garage_name, area, mobile, nic, scheme_id NULL, customer_id NULL, notes, is_active)
`commission_schemes` (id, name, type FLAT/CATEGORY/FIXED_PER_ITEM/TIERED, base SALES/GROSS_PROFIT, include_non_stock, payable_on POSTING/FULL_PAYMENT, default_rate_bp)
`commission_rules` (scheme_id, category_id NULL, make_id NULL, item_id NULL, rate_bp, fixed_amount)
`commission_tiers` (scheme_id, from_amount, to_amount NULL, rate_bp, fixed_amount)
`commission_entries` (id, mechanic_id, business_date, source_type, source_id, base_amount, amount, status PENDING/PAYABLE/PAID/REVERSED, payment_id NULL)
`commission_payments` (id, number, business_date, mechanic_id, amount, method, cash_account_id NULL, bank_account_id NULL, cheque_id NULL, setoff_customer_id NULL, status)

## 7. Backend commands
`mechanics_search/get/create/update/deactivate/card`, `commission_schemes_*`, `mechanics_bulk_assign`, `commission_payable`, `commission_payment_post/print`, `commission_statement`, `commission_summary`.

## 8. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| Commission earned | Commission expense | Commission payable |
| Commission reversed | Commission payable | Commission expense |
| Payment | Commission payable | Cash / Bank / Accounts receivable (set-off) |

## 9. Acceptance criteria
- F15-AC-001 Flat 5 % scheme; invoice net 10,000 with mechanic A-01 → entry of 500, Pending; expense 500.
- F15-AC-002 Return of 2,000 from that invoice → entry of −100.
- F15-AC-003 Credit invoice with payable at full payment → entry becomes Payable after the receipt settles the invoice.
- F15-AC-004 Paying all payable entries for A-01 → voucher `CP-000001`; entries marked Paid.
- F15-AC-005 A mechanic without a scheme → no commission entry.
