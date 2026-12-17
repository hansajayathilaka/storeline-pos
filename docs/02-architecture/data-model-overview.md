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
| `ap_entries`, `ap_allocations`, `supplier_payments`, `supplier_bills`, `supplier_bill_lines`, `supplier_notes`, `supplier_note_lines` | F12 | Payables |
| `grns`, `grn_lines`, `grn_extra_costs`, `purchase_returns`, `purchase_return_lines` | F13 | Goods receiving and returns |
| `label_templates`, `label_jobs`, `label_job_lines`, `label_sheet_state` | F14 | Labels |
| `mechanics`, `commission_schemes`, `commission_rules`, `commission_tiers`, `commission_entries`, `commission_payments` | F15 | Mechanics and commission |
| `gl_accounts`, `fiscal_years`, `gl_periods`, `journal_entries`, `journal_lines`, `posting_map` | F16 | General ledger |
| `bank_accounts`, `cash_accounts`, `gl_vouchers`, `gl_voucher_lines`, `bank_reconciliations`, `bank_reconciliation_items`, `journal_scheduled_reversals` | F16 | Cash, bank, reconciliation (migration 0033 adds the reconciliation lifecycle, its CHECKs, one-draft index and append-only triggers; migration 0034 adds the year-end close window and the locked-year guards) |
| `tax_codes`, `tax_rates`, `document_tax_lines` | F17 | Tax |
| `report_presets` | F18 | Saved report filters |
| `document_templates`, `print_log` | F19 | Templates and print history |
| `backup_runs` | F20 | Backup history (migration 0032 adds `audit_seq`, the audit position of the run, and `pruned_at`, set when rotation removes the file) |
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
suppliers 1─* ap_entries *─* (payments, credit notes) via ap_allocations
every posted document ─► journal_entries 1─* journal_lines ─► gl_accounts
```

## 3. Source references

Ledger rows (`stock_movements`, `ar_entries`, `ap_entries`, `journal_entries`, `cheque_events`, `commission_entries`) carry `source_type` + `source_id` + `source_line_id`. Every entry links back to its document. `ap_entries` has a partial unique index on (`doc_type`, `doc_id`, `supplier_id`) for `GRN` and `PURCHASE_RETURN` rows (migration 0020): one goods payable per document and supplier. A POSTED `grns` row keeps its `journal_entry_id` and reversal columns (migration 0021); the reversal sets them once on POSTED → REVERSED.

## 4. Integrity checks (F20)

| Check | Rule |
|---|---|
| IC-1 | `stock_balances.qty` = Σ `stock_movements.qty` per item |
| IC-2 | Σ `cost_layers.qty_remaining` = on-hand (when on-hand ≥ 0) |
| IC-3 | Each customer's ledger (Σ `ar_entries`) = the AR control lines journaled against that customer; Σ all customers = receivables control account (F10-BR-001) |
| IC-4 | Same for suppliers and the payables control account |
| IC-5 | Every journal entry balances (checked by `check_db`, slice 9) |
| IC-6 | Inventory control account = Σ stock value (FIFO layers, plus unfunded issues at cost) |
| IC-7 | Commission payable account = Σ unpaid commission |
| IC-8 | No gaps in number series for posted documents |
| IC-9 | Stock balance value (`stock_balances.value_e4`, cents × 10⁴) = Σ layer value + unfunded at cost; `value` = rounded `value_e4`; Σ movement cents (`total_cost` + `settlement_cost`) = `value` (slice 10) |
| IC-10 | Consumption totals agree with movements and layers: each issue's consumed + unfunded = issued; each inbound's settled = its settlements; each layer's loss = its consumptions (slice 10) |
| IC-11 | An unfunded consumption is settled at most once and its settlement fields are set together (slice 10) |
| IC-12 | Receivables open items and allocations: every item's allocations on its side stay within 0..size; every allocation links a debit and a credit item of one customer; each posted receipt's header equals the cash and discount it allocated (F10-FR-011, F10-BR-003; slice 13) |

## 5. Implementation status (F06 counter sales, slice 12)

- Migration `0022_sales_invoicing.sql`: `sales_invoices.journal_entry_id` and `void_journal_entry_id`; `sales_invoice_lines.price_reason`; `sales_tenders` gains `bank_id`, `branch`, `cheque_no`, `cheque_date` (table rebuilt, rows kept); `cheques` (minimal F11) with identity frozen after insert; `ar_entries` (append-only; SALE > 0, SALE_VOID < 0) and `ar_allocations` (append-only, amount > 0). A posted invoice may change only `printed_count` and the void fields; lines and tenders are editable only while DRAFT.
- Posting map: `SALE.SERVICE` → account 4200 (non-stock sales income).
- IC-3 is implemented in `sl_infra_sqlite::integrity::ic3_violations` (slice 13: per customer). For each customer, Σ `ar_entries.amount` equals the AR control lines journaled with that customer as party. Each on-account SALE entry equals its invoice's amount on account. Allocations do not change the GL. IC-3 is part of `violations()`, so `assert_integrity` checks it after every posting test.
- Deferred: `cash_ups`; `sales_drafts` (unused). The open balance is derived from `ar_entries` and `ar_allocations` (see §6).

## 6. Implementation status (F07 returns, F10 receivables, slice 13)

- Migration `0023_returns_receivables.sql`: `ar_allocations` rebuilt as a link between one debit item and one credit item (`debit_entry_id`, `credit_entry_id`, `amount`, `discount_amount`, `source_type`, `source_id`); reversals are rows with the opposite sign, so the table stays append-only. `ar_entries` gains `due_date` (set on debit items, F10-BR-002) and the doc types `SALE_RETURN`, `RECEIPT` and `RECEIPT_VOID`. `cheques` accepts source `RECEIPT`. New tables `sales_returns`, `sales_return_lines` (F07 §6), `receipts`, `receipt_tenders` (F10 §6).
- `ar_open_items` is not a table. Open items are derived from `ar_entries` less the allocations (decision: derived, so the ledger stays the single source). The F10 spec §6 table name is kept for the derived view.
- Posting keys added: `RECEIPT.CARD` (account 1040) and `SALE_RETURN.AR` (account 1200, AR control).
- Permissions added: `receivables.receipt.reverse`, `receivables.receipt.discount` (Owner, Manager).
- IC-3 now checks each customer, not only the total. IC-12 is new. Both run in `violations()`, so `assert_integrity` checks them after every posting test.
- Migration `0036_customer_notes_write_off.sql`: `customer_notes` (one row per CN-/DN- note; `source` MANUAL or WRITE_OFF; links to its `ar_entries` row and journal, set once) and `customer_note_lines` (line amount and GL account, optional `debit_entry_id` for a credit note that settles an invoice). Both are append-only. `ar_entries` and `ar_allocations` are rebuilt to allow the note document types and the `CUSTOMER_NOTE` allocation source. Posting key `CUSTOMER_NOTE.AR` (AR control). Permission `receivables.write_off` (Owner, Manager).
- Migration `0037_label_template_default.sql`: a partial unique index allows one default label template (`label_templates.is_default`). The repository clears the old default before it sets a new one. No table or column changes: a label template's `version` is bumped in code when its name or layout changes (F14 §9).
- Migration `0038_turnover_levy.sql`: `tax_codes.kind` accepts `TURNOVER_LEVY`. SQLite cannot alter a CHECK, so the table is copied to a temporary table, dropped and recreated, and the rows are copied back under deferred foreign keys. Rates and lines keep their references. No new columns.
- Migration `0039_recurring_vouchers.sql`: `recurring_voucher_templates` (code unique, PAYMENT or RECEIPT, CASH or BANK_TRANSFER, due day 1–28, start and optional end period), `recurring_voucher_lines` (line amount above zero) and `recurring_voucher_instances` (one per template and period, `UNIQUE(template_id, period)`, status DRAFT, POSTED or SKIPPED, a link to the voucher once posted). Triggers allow the decision once only, keep the draft identity fixed, forbid deletes, and check the voucher link. Templates are versioned by `row_version`.
- Migration `0040_voucher_print_templates.sql`: built-in `document_templates` rows for `GL_VOUCHER` and `GL_JOURNAL` (dot-matrix and A4). No table changes: print log rows already take any doc type.

## 7. Implementation status (F19 printing, F14 labels, slice 15)

- Migration `0025_documents_print_labels.sql`: `document_templates` gets a unique index on (doc_type, printer_kind, name, version) and one default per doc type and printer kind; the shop-wide `document_printer_map` row (user_id NULL) is unique per doc type; `print_log` gets an index on (doc_type, doc_id, id); `label_jobs` gains `requested_start_position`. Built-in templates are seeded (not editable in place; a change is a new version).
- Permissions: printing uses each document type's own rights (see `sl_app::documents::print_permissions`); template changes and printer set-up need `settings.edit`; the print log is visible to anyone who can print or read settings.
- Deferred: a `document_templates` delete. No rendered output is stored; A4/A5 pages are delivered to the print sink and not kept.

