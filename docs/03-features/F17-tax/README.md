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
Tax settings (Settings › Tax, `settings.tax`) · Tax codes & rates (Settings › Tax codes, `settings.taxCodes`) · Tax reports (Reports › Tax, `reports.tax`).

- **Settings:** enabled toggle, price basis, invoice mode and effective date. F5 validates the change without saving (`tax_enable` with `validate_only`); F7 turns tax on and F8 turns it off, both behind a confirmation. F9 opens the settlement dialog; F10 opens the F18 report viewer.
- **Codes & rates:** list (inactive codes optional), create, edit, deactivate, and add a rate with an effective date (percent entered, stored as basis points). Kinds: STANDARD, ZERO_RATED, EXEMPT and TURNOVER_LEVY (the rate field is hidden for EXEMPT).
- **Reports:** output, input and summary for a date range; F10 opens the F18 viewer.
- **Tests:** `ui/src/screens/f17-tax/tax.logic.test.ts`, `ui/src/lib/api/bridge/BridgeVouchers.test.ts` (F17 tax block).

## 6. Data
`tax_codes` (id, code, name, kind, output_account_id, input_account_id, recoverable) · `tax_rates` (tax_code_id, rate_bp, effective_from) · `document_tax_lines` (doc_type, doc_id, tax_code_id, taxable_amount, tax_amount).
Sales, return and GRN lines carry `tax_code_id` and `tax_amount`.

## 7. Backend commands
`tax_settings_get/update`, `tax_codes_*`, `tax_rates_add`, `tax_report_output/input/summary(period)`, `tax_enable(validate_only)`, `tax_disable`, `tax_settlement_preview`, `tax_settle`.

## 8. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| Sale with tax | Cash / AR | Sales; Tax payable |
| Purchase with recoverable tax | Inventory; Input tax | Accounts payable |
| Tax settlement (`tax_settle`, JE-, source `TAX_SETTLEMENT`) | Tax payable (output tax) | Input tax (recoverable); Cash or Bank for the difference |

## 9. Acceptance criteria
- F17-AC-001 With tax off, the invoice screen and print have no tax elements and the ledger has no tax lines.
- F17-AC-002 Inclusive 18 % (example) on a 1,180 line → taxable 1,000.00, tax 180.00.
- F17-AC-003 Rate change effective on the 1st of a month: invoices dated earlier use the old rate.

## 10. Implementation status (slice 17)
- Built, off by default: migration `0027_tax.sql` (`tax_codes` with kind, accounts, recoverable flag; append-only `tax_rates`; append-only `document_tax_lines` with direction, price basis, taxable and tax amounts; `tax_status`/`tax_no` on customers and suppliers; `tax_code_id`/`tax_amount` on GRN and return lines; settings; the `TAX-` series from `0002`). Seeds: `VAT` (Standard, 2100 output / 1400 input, recoverable; its rate is entered on enablement), `ZERO` (rate 0 from 2000-01-01), `EXEMPT`. Domain rules in `sl_domain::tax`; services in `sl_app::tax`; DTOs in `sl_contract::tax`.
- Settings: `tax.enabled` (off), `tax.price_basis` (INCLUSIVE), `tax.invoice_mode` (ON_REQUEST), `tax.effective_from` (set by enablement).
- Per-line tax on sales invoices (F17-FR-003/005), sales returns, GRN (recoverable input tax to 1400, non-recoverable added to cost) and purchase returns. Each posting writes `document_tax_lines`; returns and voids write negated copies, so a sale and its void net to zero.
- Customers and suppliers carry a tax status. A registered customer on a TAX invoice needs a tax number; its invoice takes a `TAX-` number when `tax.invoice_mode` is ALL or the posting asks for a tax invoice.
- `tax_enable` validates the company tax number, the VAT code and its accounts, a rate in force and an open period. `tax_disable` leaves posted documents unchanged.
- Reports: `tax_report_output`, `tax_report_input`, `tax_report_summary` (GL_VIEW), grouped by code and rate.
- Tests: `crates/sl-app/tests/tax.rs` (F17-AC-001..003, F17-BR-001..003, F17-FR-006 for GRN input tax and purchase-return reversal).
- **Settlement (F17 §8, slice 19):** `tax_settle` clears every TAX control account to zero as of the business date and posts one journal entry (`JE-`, source `TAX_SETTLEMENT`, idempotent on `client_request_id`). If output tax exceeds input tax, the difference is paid from a cash or bank account (`cash_account_id` or `bank_account_id`, required only for a non-zero difference); if input exceeds output, it is received into that account. A later settlement carries only tax posted since the last one. Refused with `NOTHING_TO_SETTLE` when every TAX account is already zero. The F17 §8 wording said "voucher"; the system journal form was chosen so the settlement is not a manual voucher. Tests: `crates/sl-app/tests/tax.rs` (`f17_s8_*`).
- Deferred: rollback tests for tax posting (refusals happen before any write). The TAX invoice print layout is built in slice 20 (§11); the tax reports export to CSV and XLSX through `report_export` (FR-007). The item and party tax fields are built in slice 21 (§12).

## Turnover levy (slice 18)

- **Kind:** `TURNOVER_LEVY` is a tax code kind (migration `0038_turnover_levy.sql`, which rebuilds `tax_codes` with the widened CHECK and keeps the foreign keys intact). It takes rates with effective dates, like a Standard code.
- **Calculation:** levy = period turnover × rate, rounded half away from zero to the cent (`turnover_levy` in `sl-domain`). Turnover is the net REVENUE of the ledger for the period (sales less returns, tax excluded). The rate in force on the period's end date applies; a code with no rate in force contributes nothing.
- **Not on lines:** a levy code is refused on a document line (`TAX_CODE_LEVY`), carries no line tax and needs no tax accounts. It appears in `tax_summary` as "Turnover levy (not netted)" and is not netted against output or input tax.
- **Report:** `turnover_levy` (F18, GL view) needs both from and to dates; it shows each levy code with its rate, turnover and levy.
- **Tests:** `crates/sl-app/tests/tax.rs` (`f17_fr_002_turnover_levy_*`, `f17_fr_002_levy_rate_applies_from_its_effective_date`); `crates/sl-domain/src/tax.rs` (`f17_fr_002_turnover_levy_*`).
- **Screens:** the Tax codes screen creates `TURNOVER_LEVY` codes and rates; the levy is not netted in the settlement.

## 11. TAX invoice layout and export (slice 20)

- **Layout (F17-FR-005).** A sales invoice whose number is a `TAX-` number prints as **TAX INVOICE**, on the dot-matrix, thermal and A4 layouts (and the PDF of A4). The invoice template family is the same as before: the tax block is part of the invoice view, so no new template type is needed (F19 §10). The block shows the shop's tax registration no. (company profile), the customer's tax no. when the customer is REGISTERED, and the tax per code and rate (`VAT 18.00%`: taxable and tax) with the tax total: "TAX" before the net total when prices exclude tax, "INCLUDED TAX" after it when they include it (the price basis of the posted lines).
- **Tax off (F17-AC-001).** The block exists only when the invoice has tax lines or a `TAX-` number. A shop with tax off never writes either, so its invoices print no tax element. A TAX invoice printed after tax is switched off keeps its block (posted documents keep their tax, F17-BR-003). A void invoice nets to zero and shows no summary lines.
- **Plain invoice with tax on.** An INV- invoice with tax lines prints the tax summary and the shop's tax number, but not the TAX INVOICE title, and no customer tax no.
- **Code:** `sl_app::documents::tax_block` builds the view from `document_tax_lines` (`SALE`), the company profile and the customer; `sl_infra_print` renders it in `dm_invoice.rs` and `thermal_receipt.rs`, and the A4/PDF path renders the same block through the generic document layout (meta, totals, notes).
- **Tests:** `crates/sl-app/tests/tax_invoice_print.rs` (`f17_fr_005_*`, `f17_ac_001_with_tax_off_*`): the dot-matrix, thermal and PDF text of a TAX invoice; tax off prints no tax element; a plain invoice with tax shows the summary only.
- **Exports (F17-FR-007):** tax output, input, summary and turnover levy run and export to CSV and XLSX through `report_export` (F18-AC-003).
- **Not built:** the gaps of the item and party tax fields are listed in §12.

## 12. Item and party tax fields (slice 21, F17-FR-004)

- **Status:** built. The item default tax code, and the customer and supplier tax status (REGISTERED with a tax no., UNREGISTERED or EXEMPT), are set from the item and party screens and through the API. No migration: the columns come from `0027_tax.sql`.
- **Shown only while tax is on** (F17-FR-001). The screens read `tax_settings_get` and `tax_codes_list`; a user without `settings.view`, or tax off, sees none of these fields.
- **Backend.** `customers_create`/`customers_update` and `suppliers_create`/`suppliers_update` take optional `tax_status` and `tax_no`. On create an omitted status is UNREGISTERED; on update an omitted status and number leave the stored values. A registered party needs its tax number (`VALIDATION`, field `tax_no`). The other statuses store no number, so a number given with UNREGISTERED or EXEMPT is dropped (the earlier code kept it). The write is in the same transaction as the audit row, whose diff records `tax_status` and `tax_no`. A refused write changes nothing. `items_create`/`items_update` take `tax_code_id`; an unknown or inactive code is refused (`VALIDATION`).
- **Item screens.** The item card (General tab) and the item create dialog show "Default tax code": the active line codes (STANDARD, ZERO_RATED, EXEMPT, OUT_OF_SCOPE). The item's current code stays listed if it is inactive. A new item starts with the first active STANDARD code. The card sends the code only when it changes, because `items_update` refuses an inactive code on any change to the item.
- **Party screens.** The customer card edit dialog and the customer quick-create on the invoice screen show tax status and tax no. The customer card header shows the status (and the number when registered). The supplier card header shows the status; **Alt+T** opens the supplier tax status dialog (`suppliers_tax_status_set`, which needs `suppliers.edit`).
- **Code.** Pure rules and the tax-field gate in `ui/src/lib/tax/` (`partyTax.ts`, `taxFields.svelte.ts`); the shared field pair in `ui/src/lib/tax/PartyTaxFields.svelte`; the supplier dialog in `ui/src/screens/f12-suppliers/SupplierTaxDialog.svelte`. Service rules in `sl_app::tax` (`party_tax`, `party_tax_change`, `check_item_code`).
- **Tests.** `crates/sl-app/tests/party_tax.rs` (`f17_fr_004_*`, 12 tests: validation, persistence, clearing, audit, the cashier's refusal, item code set and refused when inactive, tax still off); `ui/src/lib/tax/partyTax.test.ts` (rules and the gate, 10 tests); `ui/src/lib/api/bridge/BridgePartyTax.test.ts` (translation and the bridge routes, 10 tests). The live check is in [dev-environment](../../04-plan/dev-environment.md) (slice 21).
- **Gaps.**
  - An item's default tax code cannot be cleared: `items_update` treats an absent code as no change. Choose EXEMPT or OUT_OF_SCOPE for an item that carries no tax.
  - There is no supplier create screen and no full supplier edit screen; the tax status is set from the supplier card dialog only.
  - The item list does not show the tax code column.
  - The browser (Playwright) check of these screens at 1366×768 was not run.
  - The UI bundle budget: see the dev-environment note for slice 21 and architecture §5.

