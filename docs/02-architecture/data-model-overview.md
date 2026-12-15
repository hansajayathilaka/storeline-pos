# Data Model Overview

Column-level definitions are in each feature spec. This page lists every table, its owning feature and the main relationships. Common columns (data-conventions §5) are not repeated.

## 1. Tables

| Table | Owner | Purpose |
|---|---|---|
| `users`, `roles`, `role_permissions`, `user_roles`, `sessions`, `owner_recovery` | F01 | Login and access control |
| `company_profile`, `settings`, `number_series`, `printer_profiles`, `document_printer_map` | F02 | Shop identity, configuration, numbering, printers |
| `categories`, `makes`, `vehicle_brands`, `vehicle_models`, `countries`, `banks`, `units` | F03 | Reference lists |
| `items`, `item_barcodes`, `item_fitments`, `item_equivalents`, `item_price_history`, `items_fts` | F04 | Item catalogue and search |
| `stock_movements`, `stock_balances`, `cost_layers`, `cost_layer_consumptions` | F05 | Inventory ledger and FIFO |
| `stock_counts`, `stock_count_lines`, `stock_adjustments`, `stock_adjustment_lines` | F05 | Counts and adjustments |
| `sales_invoices`, `sales_invoice_lines`, `sales_tenders`, `sales_drafts`, `cash_ups` | F06 | Counter sales |
| `sales_returns`, `sales_return_lines` | F07 | Sales returns |
| `quotations`, `quotation_lines`, `quotation_invoice_links` | F08 | Quotations and proforma invoices |
| `insurance_bills`, `insurance_bill_lines`, `insurance_bill_invoice_links` | F09 | Insurance claim bills |
| `customers`, `customer_groups` | F10 | Customer master |
| `ar_open_items`, `ar_allocations`, `ar_entries`, `receipts`, `receipt_tenders`, `customer_notes`, `customer_note_lines` | F10 | Receivables |
| `cheques`, `cheque_events`, `bank_deposits` | F11 | Cheques |
| `suppliers` | F12 | Supplier master |
| `ap_open_items`, `ap_allocations`, `ap_entries`, `supplier_payments`, `supplier_bills`, `supplier_bill_lines`, `supplier_notes`, `supplier_note_lines` | F12 | Payables |
| `grns`, `grn_lines`, `grn_extra_costs`, `purchase_returns`, `purchase_return_lines` | F13 | Goods receiving and returns |
| `label_templates`, `label_jobs`, `label_job_lines`, `label_sheet_state` | F14 | Labels |
| `mechanics`, `commission_schemes`, `commission_rules`, `commission_tiers`, `commission_entries`, `commission_payments` | F15 | Mechanics and commission |
| `gl_accounts`, `fiscal_years`, `gl_periods`, `journal_entries`, `journal_lines`, `posting_map` | F16 | General ledger |
| `bank_accounts`, `cash_accounts`, `gl_vouchers`, `gl_voucher_lines`, `bank_reconciliations`, `bank_reconciliation_items` | F16 | Cash, bank, reconciliation |
| `tax_codes`, `tax_rates`, `document_tax_lines` | F17 | Tax |
| `report_presets` | F18 | Saved report filters |
| `document_templates`, `print_log` | F19 | Templates and print history |
| `backup_runs` | F20 | Backup history |
| `audit_log` | F21 | Audit trail |
| `import_runs`, `import_issues` | F22 | Data import tracking |

## 2. Main relationships

```
items 1─* item_barcodes, item_fitments, stock_movements, cost_layers
cost_layers 1─* cost_layer_consumptions *─1 stock_movements
sales_invoices 1─* sales_invoice_lines ─► stock_movements (SALE)
sales_invoices 1─* sales_tenders ─► cheques
sales_invoices 0─1 ar_open_items           sales_invoices *─0..1 mechanics ─► commission_entries
grns 1─* grn_lines ─► stock_movements (GRN) ─► cost_layers ; grns 0─1 ap_open_items
customers 1─* ar_open_items *─* (receipts, credit notes) via ar_allocations
suppliers 1─* ap_open_items *─* (payments, credit notes) via ap_allocations
every posted document ─► journal_entries 1─* journal_lines ─► gl_accounts
```

## 3. Source references

Ledger rows (`stock_movements`, `ar_entries`, `ap_entries`, `journal_entries`, `cheque_events`, `commission_entries`) carry `source_type` + `source_id` + `source_line_id`. Every entry links back to its document. `ap_entries` has a partial unique index on (`doc_type`, `doc_id`, `supplier_id`) for `GRN` and `PURCHASE_RETURN` rows (migration 0020): one goods payable per document and supplier. A POSTED `grns` row keeps its `journal_entry_id` and reversal columns (migration 0021); the reversal sets them once on POSTED → REVERSED.

## 4. Integrity checks (F20)

| Check | Rule |
|---|---|
| IC-1 | `stock_balances.qty` = Σ `stock_movements.qty` per item |
| IC-2 | Σ `cost_layers.qty_remaining` = on-hand (when on-hand ≥ 0) |
| IC-3 | Customer balance = Σ open amounts; Σ all customers = receivables control account |
| IC-4 | Same for suppliers and the payables control account |
| IC-5 | Every journal entry balances (checked by `check_db`, slice 9) |
| IC-6 | Inventory control account = Σ stock value (FIFO layers, plus unfunded issues at cost) |
| IC-7 | Commission payable account = Σ unpaid commission |
| IC-8 | No gaps in number series for posted documents |
| IC-9 | Stock balance value (`stock_balances.value_e4`, cents × 10⁴) = Σ layer value + unfunded at cost; `value` = rounded `value_e4`; Σ movement cents (`total_cost` + `settlement_cost`) = `value` (slice 10) |
| IC-10 | Consumption totals agree with movements and layers: each issue's consumed + unfunded = issued; each inbound's settled = its settlements; each layer's loss = its consumptions (slice 10) |
| IC-11 | An unfunded consumption is settled at most once and its settlement fields are set together (slice 10) |

## 5. Implementation status (F06 counter sales, slice 12)

- Migration `0022_sales_invoicing.sql`: `sales_invoices.journal_entry_id` and `void_journal_entry_id`; `sales_invoice_lines.price_reason`; `sales_tenders` gains `bank_id`, `branch`, `cheque_no`, `cheque_date` (table rebuilt, rows kept); `cheques` (minimal F11) with identity frozen after insert; `ar_entries` (append-only; SALE > 0, SALE_VOID < 0) and `ar_allocations` (append-only, amount > 0). A posted invoice may change only `printed_count` and the void fields; lines and tenders are editable only while DRAFT.
- Posting map: `SALE.SERVICE` → account 4200 (non-stock sales income).
- IC-3 is implemented in `sl_infra_sqlite::integrity::ic3_violations`: Σ (debit − credit) on accounts with control kind `AR` = Σ `ar_entries.amount`, and each on-account SALE entry equals its invoice's amount on account. Allocations do not change the GL. IC-3 is part of `violations()`, so `assert_integrity` checks it after every posting test.
- Deferred: `ar_open_items` (the open balance is derived from `ar_entries` less `ar_allocations` until F10 receipts are built); `cash_ups`; `sales_drafts` (unused).
