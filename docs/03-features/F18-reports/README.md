# F18 — Reports & Dashboard

## 1. Purpose
One catalogue of every report with its filters and columns, plus the common behaviour all reports share and the owner's dashboard.

## 2. Actors
All roles, limited by report permissions.

## 3. Common requirements
| ID | Requirement | Pri |
|---|---|---|
| F18-FR-001 | Every report: filter panel → run → paged on-screen grid with totals; sort by column; drill-down to the document, item or party. | M |
| F18-FR-002 | Output: screen, print (A4/A5, or dot-matrix text with a page header of date, report name and page no.), PDF, XLSX, CSV. | M |
| F18-FR-003 | Report header: shop name, report title, filters used, run date/time, user. | M |
| F18-FR-004 | Permission per report group (`reports.sales`, `reports.stock`, `reports.profit`, `reports.ar`, `reports.ap`, `reports.gl`, `reports.export`). Cost and profit columns are hidden without `items.view_cost`. | M |
| F18-FR-005 | Saved filter presets per user (e.g. "My daily sales"). | S |
| F18-FR-006 | Reports are read-only; long reports show progress and can be cancelled. | M |
| F18-FR-007 | Owner dashboard: today's sales (cash/credit), gross profit, receipts, cheques due today and overdue, low-stock count, negative-stock count, overdue receivables, payables due this week, last backup, integrity check status. | S |

## 4. Catalogue

### Sales
| Report | Filters | Key columns |
|---|---|---|
| Daily sales summary | date, user | cash sales, credit sales, returns, cheques, card, receipts on account, expected cash |
| Invoice register | date range, customer, salesperson, mechanic, number range, status | date, no., customer, salesperson, mechanic, net, paid, on account, status |
| Sales by item | period, category, make, vehicle model, supplier | qty, revenue, FIFO cost, gross profit, GP % |
| Sales by category / make / customer / salesperson | period | revenue, gross profit |
| Gross profit by invoice | period | net, cost, gross profit, GP % |
| Sales returns register | period, reason | date, no., original invoice, customer, amount, reason |
| Quotations | date range, number, status | date, no., customer, item, qty, price, amount, status |
| Insurance claim bills | date range, salesperson, customer, insurer | date, no., insurer, claim no., vehicle no., amount |
| Price override log | period, user | invoice, item, minimum price, price given, approver, reason |

### Stock
| Report | Filters | Key columns |
|---|---|---|
| Price list | sort and filter by code, part no., make, category, vehicle model, bin location, description | item, make, vehicle model, selling price |
| Stock balance | same sort/filter; category subtotals with item count | code, description, qty, unit cost, value |
| Stock valuation as of date | date, category | qty, FIFO value |
| Reorder report | supplier, category, make, vehicle model, bin location | item, part no., description, on hand, reorder level, reorder qty, suggested qty, last cost, preferred supplier — items with on hand ≤ reorder level |
| Sales velocity & order suggestion | make or category, date range, cover factor (number of future periods), all items / to-order only | item, part no., qty sold in range, forecast = qty sold × factor, qty purchased in range, on hand, **suggested order = max(0, forecast − on hand)** |
| Item stock ledger | item, date range | movements with running balance |
| Negative stock exceptions | as of date | item, on hand, unfunded qty, last sale |
| Slow-moving stock | days without a sale | item, on hand, value, last sale |
| Stock count variance | count | system qty, counted qty, difference, value |
| Stock adjustments register | period, reason | date, no., item, qty, value, reason |

### Purchasing
| Report | Filters | Key columns |
|---|---|---|
| GRN register | date range, supplier | date, GRN, supplier invoice, item, qty, supplier price, discount %, margin %, selling price, cost, value |
| Purchases by supplier / item / category | period | qty, value |
| Purchase returns register | period, supplier | date, no., supplier, amount, reason |
| Price change report | period | item, old/new selling price, old/new cost, GRN |

### Customers (F10, F11)
Customer balances · customer list · open invoices · customer statement · ageing summary and detail · receipts register · overdue follow-up list · post-dated cheques register · deposited and returned cheques.

### Suppliers (F12)
Supplier balances · overdue balances · outstanding invoices · ageing · supplier statement · payments register · payment proposal · issued cheques.

### Mechanics (F15)
Commission statement · commission summary · sales by mechanic.

The mechanic reports and filters are hidden while `modules.mechanics` is off, the insurance claim bills report while `modules.insurance` is off, and the vehicle filters while `modules.vehicles` is off (F02 §4.1).

### Accounts (F16, F17)
Trial balance · profit & loss · balance sheet · account ledger · day book · voucher register · cash book · bank book · bank reconciliation report · monthly comparison · tax reports.

### System
Audit log (F21) · backup history (F20) · import report (F22) · integrity check report.

## 5. Data
`report_presets` (id, user_id, report_id, name, filters_json).

## 6. Backend commands
Built in this slice (sl-contract `reports.rs`, sl-app `reports.rs`):

- `report_run(report_id, filters)` returns the report as columns, rows (each with an optional drill-down), totals and filter options. The 64 reports served are `daily_sales_summary`, `invoice_register`, `stock_valuation`, `receivables_ageing` (slice 5); batch A, the sales and purchasing reports `sales_by_item`, `sales_by_category`, `sales_by_make`, `sales_by_customer`, `sales_by_salesperson`, `gross_profit_by_invoice`, `sales_returns`, `quotations`, `insurance_bills`, `price_override_log`, `grn_register`, `purchases_by_supplier`, `purchases_by_item`, `purchases_by_category`, `purchase_returns` and `price_change`; and batch B, the stock reports `price_list`, `stock_balance`, `reorder`, `sales_velocity`, `item_stock_ledger`, `negative_stock`, `slow_moving_stock`, `stock_count_variance`, `stock_adjustments_register`; the customer reports `customer_list`, `customer_balances`, `open_invoices`, `customer_statement`, `receipts_register`, `overdue_follow_up`, `postdated_cheques_register`, `deposited_returned_cheques`; the supplier reports `supplier_balances`, `supplier_overdue`, `supplier_outstanding_invoices`, `supplier_ageing`, `supplier_statement`, `payments_register`, `payment_proposal`, `issued_cheques`; and the mechanic reports `commission_statement`, `commission_summary`, `sales_by_mechanic`; and batch C, the accounts reports `trial_balance`, `profit_and_loss`, `balance_sheet`, `account_ledger`, `day_book`, `cash_book`, `bank_book`, `bank_reconciliation_report`, `monthly_comparison`, `tax_output`, `tax_input` and `tax_summary`, and the system reports `audit_log`, `backup_history`, `import_report` and `integrity_check_report`. Batch A rules: sales figures are invoice lines less posted sales-return lines; FIFO cost comes from the stock layers; cost, profit and GP % columns and the purchase value columns are shown only with `items.view_cost`, and the gross profit report needs `reports.profit`; purchasing reports need `stock.view`. Batch B rules: stock reports need `stock.view` or `reports.profit`, and their cost and value columns need `items.view_cost`; customer ledger reports need `receivables.receipt` or `receivables.adjust`; cheque registers need `cheques.manage`, `receivables.receipt` or `payables.payment`; supplier ledger reports need `payables.payment` or `payables.adjust`; mechanic reports need `reports.sales`. A statement or item ledger run without its subject returns no rows and the choice list for the filter panel. Paging (slice 18): `report_run` takes optional `page` (from 1) and `page_size` (1–500, default 100 when paging is asked for); without them every row is returned, as before. The result carries `total_rows`, so the viewer shows "Page x of y · n rows". Export and print always write every row. The mock handlers return every row.
- `report_export(report_id, filters, format)` returns the file: CSV as text, XLSX as base64 bytes. Totals in the file equal the screen totals.
- `report_print(report_id, filters, kind)` returns the text layout (dot-matrix 136 columns, thermal 48) through the F19 renderer, with the report header. It is a preview: no print log row is written and nothing is sent to a printer.
- `report_presets_list()` and `report_presets_save(client_request_id, report_id, name, filters)`: a user's presets; a duplicate name for the same report is refused.
- `dashboard_get()` returns the owner tiles the user's permissions allow; the low-stock rule is applied in the backend.

Report queries live in `sl-infra-sqlite` behind the `ReportRepo` port (`Tx::reports()`); formatting lives in `sl-app` (report tables) and `sl-infra-print` (text layouts, CSV and XLSX encoders).

## 7. Acceptance criteria
- F18-BR-001 Bank reconciliation: the expected statement balance is the book balance less the uncleared deposits plus the uncleared payments (test `f18_br_001_bank_reconciliation_expects_the_bank_balance_less_uncleared_lines`).
- F18-BR-002 Natural sign: an asset or expense account moves by debit less credit, any other account by credit less debit; the monthly comparison covers twelve whole calendar months (tests `f18_br_002_natural_movement_takes_each_type_its_normal_side`, `f18_br_002_twelve_months_cover_whole_calendar_months`, `f18_br_002_monthly_comparison_months_add_up_to_the_period_movement`).
- F18-BR-003 Cost accounts are the cost-of-sales accounts and the inventory control account; without `items.view_cost` their lines are left out and no total that includes them is shown (test `f18_br_003_cost_accounts_are_hidden_without_items_view_cost`).
- F18-BR-004 Every posted journal entry balances: its debit lines equal its credit lines (test `f18_br_004_day_book_lines_add_up_to_balanced_entries`).
- F18-AC-001 Sales velocity: 12 sold in range, factor 2, on hand 5 → forecast 24, suggested order 19 (test `f18_ac_001_sales_velocity_forecast_and_suggested_order`).
- F18-AC-002 Reorder: an item with on hand 3 and reorder level 5 is listed; with on hand 6 it is not (test `f18_ac_002_reorder_lists_items_at_or_below_the_level`).
- F18-AC-003 Every report exports to XLSX with the same totals as on screen.
- F18-AC-004 A cashier without `items.view_cost` sees no cost or profit columns.
- F18-AC-005 Batch A sales and purchasing reports: the group rows tie to the item total, the returns are netted, and the CSV export carries the screen totals (tests `f18_ac_003_csv_export_carries_the_screen_totals`, `f18_fr_001_sales_groups_tie_to_the_item_total`).
- F18-AC-006 Gross profit by invoice needs `reports.profit`; purchasing values need `items.view_cost` (tests `f18_fr_004_gross_profit_report_needs_the_profit_permission`, `f18_fr_004_purchases_hide_value_without_items_view_cost`).
- F18-AC-007 Trial balance and balance sheet: the trial balance debits equal its credits and its totals equal the F16 trial balance; the balance sheet balances and its profit equals the F16 profit (tests `f18_ac_007_trial_balance_report_ties_to_f16_and_balances`, `f18_ac_008_balance_sheet_balances_and_profit_matches_f16`, `f18_ac_003_trial_balance_csv_carries_the_screen_totals`).
- F18-AC-008 Account ledger, cash book and bank book end at the F16 closing balance of their account; the day book shows the journal lines (tests `f18_ac_009_account_ledger_ends_at_the_f16_closing_balance`, `f16_fr_030_cash_and_bank_books_follow_the_account_balances`).
- F18-AC-009 Tax output, tax input and tax summary tie to the document tax lines (test `f17_ac_002_tax_reports_tie_to_document_tax_lines`). Every accounts and system report runs, exports and prints with the same totals, and is gated by its permission (tests `f18_fr_002_every_accounts_and_system_report_runs_exports_and_prints`, `f18_fr_004_accounts_and_system_reports_refuse_users_outside_their_group`); the catalogue marks each one available with its permission (UI `f18_ac_009_gives_every_accounts_and_system_report_an_available_catalogue_entry_with_its_permission`).
- F18-AC-010 Audit log, backup history, import report and integrity check report read their own tables and show the audit rows, the backup run size total, every import run and the integrity violations (tests `f21_fr_004_audit_log_shows_matching_rows_and_the_total`, `f20_backup_history_lists_runs_and_the_size_total`, `f22_import_report_lists_every_import_run`, `f20_fr_008_integrity_report_is_ok_then_lists_a_violation`). The filter panels of the accounts and system reports are in `filters.ts` (UI `f18_ac_010_…`).

## 9. Status (slice 6)
No new F18 report in slice 6. The F08 quotation list (`quotation_list`) and the F09 bill search (`insurance_bill_search`) are the filtered lists those documents need (F08-FR-006, F09-FR-006); a quotation report and a claim bill report in this catalogue are not built yet.

## 10. Status (batch A)
Batch A is built end to end: the sales reports (sales by item, category, make, customer and salesperson; gross profit by invoice; sales returns register; quotations; insurance claim bills; price override log) and the purchasing reports (GRN register; purchases by supplier, item and category; purchase returns register; price change). Each is served by `report_run`, and export and print use the same rows and totals. The catalogue marks these reports available; the viewer shows only the filters listed in the UI report filter table for each report.

Built beyond the list above: the purchase returns register (the catalogue lists it under purchasing) and the price change report, which lists GRN cost and selling changes and manual price edits.

Drill-down is limited to screens that take an id: sales by item opens the item card; gross profit by invoice and the price override log open the invoice.

Still to build in F18: the stock, customer, supplier, mechanic, accounts and system reports in §4 (see the list there).

## 11. Status (batch B)
Batch B is built end to end: the stock, customer, supplier, cheque and mechanic reports listed in §4 are served by `report_run`, export and print use the same rows and totals, and the catalogue marks them available. The filter panels are in `ui/src/lib/reports/filters.ts`; the viewer draws the fields in order.

Decisions taken in batch B:
- Reorder lists only items with a reorder level above zero. Suggested order = max(0, reorder level + reorder qty − on hand).
- Sales velocity suggested order = max(0, forecast − on hand), with the forecast = qty sold × cover factor (cover factor default 1, at least 1). Non-stock items are skipped.
- Stock balance adds a category subtotal row per category (keyed `sub:<category>`); totals are the item rows only, so a spreadsheet SUM does not double count.
- Slow-moving stock includes items never sold; the default is 90 days.
- Stock count variance reads the latest posted count unless `count_id` is given; with no posted count it returns no rows.
- Receipts and payments registers total POSTED documents only.
- Permissions map to the existing module permissions (`stock.view`, `reports.profit`, `receivables.*`, `payables.*`, `cheques.manage`, `reports.sales`) rather than the `reports.stock`, `reports.ar` and `reports.ap` names in the earlier draft of this list.
- The item picker is one select of all items; a LookupField picker for large catalogues is a follow-up.

Tests: `crates/sl-app/tests/reports_stock_finance.rs` covers F18-AC-001 and F18-AC-002, the stock balance tie to valuation, cost gating, the item ledger, slow-moving and count variance, customer balances against the receivables control (IC-3), open invoices, the customer statement choice list, overdue follow-up, supplier balances against the payables control (IC-4), supplier ageing buckets, payment proposal, commission summary against sales by mechanic, and the permission refusals.

Batch C (accounts and system reports) is built: see §12.

## 12. Status (batch C)
Batch C is built end to end and completes the F18 catalogue. The accounts reports (trial balance, profit and loss, balance sheet, account ledger, day book, cash book, bank book, bank reconciliation, monthly comparison, the tax output, input and summary reports) and the system reports (audit log, backup history, import report, integrity check report) are served by `report_run`; export and print use the same rows and totals; the catalogue marks them available. The catalogue now serves 64 reports.

Decisions taken in batch C:
- Permissions: trial balance, account ledger, day book, cash book, bank book, bank reconciliation, monthly comparison and the tax reports need `gl.view`; profit and loss and the balance sheet need `reports.profit`; the audit log needs `audit.view`; backup history needs `backup.run`; the import report and the integrity check report need `settings.view`.
- Cost gate: cost-of-sales accounts (sub-type cost of sales) and the inventory control account are left out for a user without `items.view_cost`; their total is not shown and the filter line reads "Hidden: no items.view_cost" (F18-BR-003).
- Profit and loss takes an optional comparison period (`compare_from`, `compare_to`, both or neither). The viewer opens it on the same period a year earlier.
- Monthly comparison: twelve whole calendar months from `from` (the first month; the viewer opens eleven months back). Each row is an account in its natural sign (F18-BR-002) with no total row, because summing account balances across accounts has no meaning.
- Account ledger, cash book and bank book take a GL account (`account_id`); without one they return the choice list and no rows. The bank reconciliation takes a bank account, an as-of date and an optional statement balance (in cents).
- Bank reconciliation is read only. The reconciliation workflow (saving a reconciliation, ticking cleared lines) is not built, so the report shows the book balance, the uncleared deposits and payments (F18-BR-001), the expected balance, the statement balance and difference when given, and the saved reconciliations by state ("None saved", or the count and the latest one).
- Audit log: the 1,000 newest rows that match the filters; the filter line reads "shown of total". The filters are a period, a text search on the number or customer, the user code, an action (exact, or a prefix ending in `.`) and an entity type. No paging.
- Backup history needs `backup.run`, which every seeded role holds (F20-FR-005: any user may run a backup), so it lists every run with its kind and size (the total is the sum of the sizes). Import report lists the import runs with their counts and issue total, not the individual issue rows. Integrity check report lists the integrity violations (IC-1 to IC-12) split into the check and the detail; with none it reads "OK: every check holds".
- The turnover levy report (`turnover_levy`) is built in slice 18 with the F17 levy kind (needs both dates). The 65 reports served now include it.
- The bank reconciliation's statement balance is a money field: a blank field keeps the previous amount (the shared money input does not clear). Clearing it needs a reload of the screen.

Tests: `crates/sl-app/tests/reports_accounts_system.rs` (17 tests, including the F16 tie-outs and F17, F20, F21 and F22 read models, the permission refusals, the cost gate and the export and print totals); `crates/sl-domain/src/reports.rs` (F18-BR-001 to F18-BR-003 unit tests); `crates/sl-app/tests/reports.rs` (the report id round trip, 64 ids). UI: `ui/src/lib/reports/catalogue.test.ts` (F18-AC-009: the 16 entries, their group and permission; every title and label is translated), `ui/src/lib/reports/filters.test.ts` (F18-AC-010: the filter panels, the first-month and comparison defaults), `ui/src/lib/api/bridge/BridgeReports.test.ts` (the account, comparison, statement and audit filters reach the backend).

Live check: the accounts and system reports were driven over HTTP against `sl-server` on a fresh demo database (see [dev-environment.md](../../04-plan/dev-environment.md)). A FOUND stock adjustment of two items and a bank account were created first, so the ledgers and statements are not all zero. 71 checks passed: all 16 reports run as the owner and export (CSV row count = screen rows) and print; the trial balance and the balance sheet balance on the live figures; the account, cash and bank choice lists return with no rows until an account is picked; the cashier and storekeeper are refused the accounts and integrity reports they lack; the storekeeper runs the backup history. `sl-cli check` passed. The browser (Playwright) check of the screens and the 1366×768 layout was not run.

## 13. Status (slice 20)

- The voucher register (`voucher_register`, F16-FR-056) is served: every payment, receipt and transfer voucher dated in the period, newest first, with the posted total. It needs `gl.view`. Its export has the same rows and total as the screen. The served reports are now 66.
- Tests: `crates/sl-app/tests/reports_accounts_system.rs` (`f16_fr_056_voucher_register_lists_vouchers_and_exports_the_screen_total`; the export loop covers it); `ui/src/lib/reports/catalogue.test.ts`.

