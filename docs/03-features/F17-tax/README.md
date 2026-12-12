# F17 — Tax (optional, off by default)

## 1. Purpose
Be ready to issue tax invoices and tax reports when the shop registers for tax, without affecting daily use while tax is off.

## 2. Actors
Owner (enable and configure), Accountant (tax reports), Cashier (no extra steps).

## 3. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F17-FR-001 | Switch `tax.enabled` (default off). When off: no tax fields, no tax lines, no tax accounts used. | M |
| F17-FR-002 | Tax codes: code, name, kind (Standard, Zero-rated, Exempt, Out of scope), rates with effective-from dates, output account, input account, recoverable flag. Seed: `VAT` (rate entered at enablement), `EXEMPT`, `ZERO`. A turnover levy kind is calculated on period turnover, not per line. | M |
| F17-FR-003 | Price basis: prices **inclusive** or **exclusive** of tax. Inclusive: tax = amount × r / (1 + r) per line. | M |
| F17-FR-004 | Item default tax code; customer and supplier tax status (registered + tax no., or exempt). | M |
| F17-FR-005 | Sales (F06/F07): tax per line and a tax summary per code on the invoice; posted to Tax payable. For a tax-registered customer the invoice prints as **TAX INVOICE** with both tax numbers and its own `TAX-` number series (setting: all invoices, or on request). | M |
| F17-FR-006 | Purchases (F13): input tax per line from the supplier's tax invoice; recoverable → Input tax account, otherwise added to cost. | M |
| F17-FR-007 | Reports: output tax (sales by tax code), input tax (purchases), tax summary per period (output − input), turnover report for levies; XLSX export. | M |
| F17-FR-008 | A rate change applies only to documents dated on or after its effective date. Posted documents keep their tax. | M |
| F17-FR-009 | Enabling tax requires the tax registration no. in the company profile, tax accounts mapped (F16), and an effective date in an open period. | M |

## 4. Business rules
- F17-BR-001 Tax is calculated per line, rounded half-up to cents; document tax = Σ line tax.
- F17-BR-002 Discounts reduce the taxable amount.
- F17-BR-003 The tax treatment of a posted document never changes.

## 5. Screens
Tax settings · Tax codes & rates · Tax reports.

## 6. Data
`tax_codes` (id, code, name, kind, output_account_id, input_account_id, recoverable) · `tax_rates` (tax_code_id, rate_bp, effective_from) · `document_tax_lines` (doc_type, doc_id, tax_code_id, taxable_amount, tax_amount).
Sales, return and GRN lines carry `tax_code_id` and `tax_amount`.

## 7. Backend commands
`tax_settings_get/update`, `tax_codes_*`, `tax_report_output/input/summary(period)`, `tax_enable(validate_only)`.

## 8. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| Sale with tax | Cash / AR | Sales; Tax payable |
| Purchase with recoverable tax | Inventory; Input tax | Accounts payable |
| Tax settlement (voucher) | Tax payable | Input tax; Bank |

## 9. Acceptance criteria
- F17-AC-001 With tax off, the invoice screen and print have no tax elements and the ledger has no tax lines.
- F17-AC-002 Inclusive 18 % (example) on a 1,180 line → taxable 1,000.00, tax 180.00.
- F17-AC-003 Rate change effective on the 1st of a month: invoices dated earlier use the old rate.
