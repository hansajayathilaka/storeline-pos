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
Quotation entry (laid out like an invoice) · List · View (Print, Convert, Revise, Cancel).

## 6. Data
`quotations` (id, number, kind QUOTE/PROFORMA, revision, business_date, valid_until, status, customer_id NULL, customer snapshot, salesperson_user_id, mechanic_id NULL, gross, discount, tax_total, net_total, notes)
`quotation_lines` (id, quotation_id, line_no, item_id NULL, description, qty, unit_price, discount_bp, amount, converted_qty)
`quotation_invoice_links` (quotation_id, invoice_id)

## 7. Backend commands
`quotation_create/update/issue/cancel/revise/get/search/print`, `quotation_convert_to_invoice`.

## 8. Acceptance criteria
- F08-AC-001 Issuing a quotation leaves stock and the ledger unchanged.
- F08-AC-002 Converting a 3-line quotation opens an invoice draft with the same lines and prices.
- F08-AC-003 A quotation past its valid-until date shows as Expired.
