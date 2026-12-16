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
Built in slice 6 (sl-contract `insurance.rs`, sl-app `insurance.rs`, migration 0030):
`insurance_bill_create`, `insurance_bill_update`, `insurance_bill_issue`, `insurance_bill_revise`, `insurance_bill_cancel`, `insurance_bill_get`, `insurance_bill_search`, `insurance_bill_print`, `insurance_bill_from_invoice`.

- Numbers come from the INS- series when a bill is first issued. A draft has no number.
- Revisions follow F08: the issued bill stays, the revision is a DRAFT with the same number, and the old revision is marked `superseded_by` when the revision is issued. Search lists the latest revision of each number.
- A chosen customer supplies the claimant's name, address and phone unless the claimant is typed. Lines are priced by the same rules as quotations, with no price floor and no stock check (F09-FR-002, F09-AC-001).
- `insurance_bill_from_invoice` takes the lines of a POSTED invoice into a new DRAFT and records the link. The invoice is not changed. Links are never removed.
- Print (`insurance_bill_print`) is titled INSURANCE CLAIM BILL (A4, A5 and dot-matrix templates seeded by 0030). A draft does not print.
- Search filters: number, claim number or claimant (query), insurer, customer, salesperson, status and date range (F09-AC-002).
- Cancel needs a reason; a DRAFT or the latest issued revision can be cancelled.
- No UI screen in slice 6: the backend and contract are built and the bridge does not wire them yet.

## 6. Acceptance criteria
- F09-AC-001 Issuing a bill with a price below cost succeeds, and stock is unchanged.
- F09-AC-002 The report filters by insurer and date.

## 7. Status
Backend, contract and print built in slice 6 (§5). Not built: the UI screen, and the F18 bill report (the search in §5 is the report filter for now).
