---
name: legacy-lookup
description: Query the old DOS system's data and source safely - table and column map of legacy/extracted/buddhika.db, record flags, where business logic lives in legacy/source, and privacy rules. Use when checking how the old system behaved, sizing data, or building import mappings and anonymised fixtures.
---

# Legacy lookup

Everything under `legacy/` is read-only and contains personal data. Report counts and anonymised examples only. See `legacy/README.md`.

## Decoded data: `legacy/extracted/buddhika.db`
| Table | Rows (2026-12) | Columns (main) |
|---|---|---|
| `stock` | 7,151 | item_code, part_no, make, category, country, vehicle_brand, vehicle_model, equal_to, description, rack, selling_price, nett_price, discount_pct, margin_pct, supplier_code, reorder_level, open/purchase/issues_stock, on_hand_derived, last_issue, last_purchase |
| `sales_header` / `sales_line` | 43,885 / 74,731 | invoice_no, date_iso, customer_code, rep_code, amount, customer_name, cheque fields, line_from/line_to → lines (item_code, description, qty, price) |
| `stock_movement` | 85,059 | item_code, store, date_iso, ref_no, qty, price, party, rep_code |
| `grn_header` / `grn_line` | 1,488 / 13,019 | grn_no, supplier, supplier_invoice, date_iso → lines (item_code, qty, rate, discount, margin, selling_price, cost) |
| `customer` / `supplier` | 164 / 135 | code, name, address, contact, num1… (numeric fields; meaning in SRS §5) |
| `customer_outstanding`, `customer_txn`, `customer_payment` | 1,073 / 1,616 / 553 | open items, ledger (dr_cr), receipts |
| `supplier_outstanding`, `supplier_txn` | 1,486 / 1,512 | open items, ledger (dr_cr) |
| `postdated_cheque` | 14 | customer_code, receipt_no, bank, due_date_iso, amount, status |
| `sales_rep`, `category`, `supplier_list`, `vehicle_model` | 24 / 1,214 / 59 / 383 | reference lists |

Every table keeps the old record `flag` (first byte): `1` active, `8` settled/closed, `Y`/`T` invoice series, `P` pending cheque, `R` returned cheque, `O` opening balance. Filter on it deliberately. Dates: use the `*_iso` columns. Money columns are decoded floats in rupees — convert with explicit rounding.

```bash
sqlite3 -readonly legacy/extracted/buddhika.db "select flag, count(*) from sales_header group by flag;"
# or, without sqlite3 installed:
python -I -c "import sqlite3,sys; c=sqlite3.connect(f'file:{sys.argv[1]}?mode=ro', uri=True); print(c.execute(sys.argv[2]).fetchall())" legacy/extracted/buddhika.db "select count(*) from stock where flag='1'"
```

## Business logic
- Start at `legacy/analysis/SRS.md` (sections cite modules and evidence) and `legacy/analysis/REPORT.md` (module map).
- Then grep `legacy/source/*.BAS`: `IV`/`NIV`/`IN*-IV`/`OUT-IV*` inventory and billing, `DR`/`INPUT-DR`/`OUT-DR*` debtors, `CR`/`INPUT-CR`/`OUT-CR` creditors, `GL`/`EDIT-GL`/`GLTRN` ledger, `START`/`MAIN` login and backup.
- Raw files (`legacy/raw-data/BAJAJ/*.DAT`) are fixed-length random records with little-endian IEEE numbers; layouts in `legacy/extracted/layouts.json`. Use them only when the decoded DB lacks a file (e.g. GL files are not decoded yet).

## Rules
- Mark each finding as *code* (file:line), *data* (query) or *inferred*.
- The old system is evidence, not the spec; `docs/` wins. Confirm business meaning with the owner.
- Fixtures: build from these tables, replace names/addresses/phones, then commit only the anonymised result.
