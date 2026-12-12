# F09 — Insurance Claim Bills

## 1. Purpose
Produce priced parts bills for vehicle insurance claims. An insurance bill is a claim document. The goods themselves are sold on a normal invoice, so the bill has no effect on stock or the accounts.

## 2. Actors
Cashier, Manager, Owner.

## 3. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F09-FR-001 | Create: date (editable), claimant name, address and phone (or account customer), insurer name, policy no., claim no., vehicle no., vehicle model, lines (item or Sundry, qty, price, discount), notes. | M |
| F09-FR-002 | No price floor. No effect on stock, receivables or the ledger. | M |
| F09-FR-003 | Link to one or more sales invoices; "Create from invoice" copies the lines. | S |
| F09-FR-004 | Status: Draft, Issued, Cancelled. Editing an issued bill creates a revision. | M |
| F09-FR-005 | Print titled "INSURANCE CLAIM BILL" (A4, A5 or dot-matrix). | M |
| F09-FR-006 | Report filtered by date range, insurer, customer, salesperson or number. | M |

## 4. Data
`insurance_bills` (id, number `INS-`, revision, business_date, status, customer_id NULL, claimant snapshot, insurer_name, policy_no, claim_no, vehicle_no, vehicle_model, salesperson_user_id, net_total, notes)
`insurance_bill_lines` (id, bill_id, line_no, item_id NULL, description, qty, unit_price, discount_bp, amount)
`insurance_bill_invoice_links` (bill_id, invoice_id)

## 5. Backend commands
`insurance_bill_create/update/issue/cancel/get/search/print`, `insurance_bill_from_invoice`.

## 6. Acceptance criteria
- F09-AC-001 Issuing a bill with a price below cost succeeds, and stock is unchanged.
- F09-AC-002 The report filters by insurer and date.
