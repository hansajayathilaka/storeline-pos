# F13 — Goods Receiving (GRN), Pricing & Purchase Returns

## 1. Purpose
Receive supplier deliveries into stock at the correct cost, set selling prices from cost plus margin, record what is owed to the supplier, and send goods back to suppliers.

## 2. Actors
Storekeeper (enter), Manager/Owner (post, set prices), Accountant (view).

## 3. Functional requirements

### 3.1 GRN entry
| ID | Requirement | Pri |
|---|---|---|
| F13-FR-001 | Header: supplier (search or quick-create), business date, supplier invoice no. (mandatory), supplier invoice date, supplier invoice total (optional control total), payment type (Credit default / Cash), notes. The number `GRN-` is assigned on posting. | M |
| F13-FR-002 | Lines: item (code, barcode or search; unknown item → quick-create dialog), qty, **supplier price**, **supplier discount %**, **unit cost** (= price × (1 − discount); editing the cost recalculates the discount), **margin %**, **selling price** (calculated, editable), value (qty × cost), label qty (default = qty). | M |
| F13-FR-003 | Defaults: supplier price = item's last supplier price; discount % and margin % = the previous line's values, or the category default margin on the first line. | M |
| F13-FR-004 | Selling price: when margin > 0 → cost × (1 + margin), with retail rounding if enabled. When margin = 0 → keep the current selling price. The current price and the change (↑/↓ %) are shown. | M |
| F13-FR-005 | "Update selling price" per line (on by default when the price changes). Changes are written to the item price history. | M |
| F13-FR-006 | Extra costs (freight, loading) in the header, spread over the lines by value into the landed cost. Payable to the same supplier, another payee, or paid in cash. | S |
| F13-FR-007 | Totals: gross, discount, net, extra costs, tax (F17), grand total. The difference from the supplier invoice total is shown; posting with a difference > Rs 1 needs confirmation. | M |
| F13-FR-008 | Save a draft and resume it later. | M |
| F13-FR-009 | `F9` calculator. | S |

### 3.2 Posting
| ID | Requirement | Pri |
|---|---|---|
| F13-FR-010 | One transaction: number; header and lines; `Inventory::receive` per stock line (GRN movement, cost layer at landed cost); item last cost, discount %, margin %, last supplier and selling price (if chosen); payable open item (credit) or cash payment; journal; audit. | M |
| F13-FR-011 | After posting, offer printing of the GRN and of labels for the label qty (F14). | M |
| F13-FR-012 | A posted GRN is read-only. Corrections are made by purchase return, or by a GRN reversal (permission) when none of its stock has been sold and no payment is allocated to it. | M |

### 3.3 Purchase returns
| ID | Requirement | Pri |
|---|---|---|
| F13-FR-020 | Purchase return `PR-` from a GRN (lines pre-filled; qty ≤ received − already returned) or free-form (supplier + items). Value = GRN cost (linked) or last cost. Reason required. | M |
| F13-FR-021 | Posting: PURCHASE_RETURN movement (uses that GRN's layers first), supplier debit item or cash refund, journal; print "PURCHASE RETURN". | M |

### 3.4 Registers
GRN register (date range, supplier: date, GRN, supplier invoice, item, qty, price, discount %, margin %, selling price, cost, value) · purchases by supplier / item / category · purchase returns · selling price change report.

## 4. Business rules
- F13-BR-001 Unit cost = supplier price × (1 − discount %), rounded to cents; value = qty × cost.
- F13-BR-002 Selling price = retail_round(trunc(cost × (1 + margin %))) when > Rs 10; otherwise rounded to cents.
- F13-BR-003 Retail rounding: last digit 0–3 → 0, 4–7 → 5, 8–9 → +10.
- F13-BR-004 GRN quantities are positive. Returns use the purchase return document.
- F13-BR-005 The newest purchase sets the item's last cost, which is the minimum selling price (F06). FIFO cost is kept separately.

## 5. Screens
GRN entry (header, grid, totals, price info panel) · Quick item dialog · GRN list/view (Print, Labels, Return, Reverse) · Purchase return entry · Registers.

## 6. Data
`grns` (id, number, business_date, supplier_id, supplier_name, supplier_invoice_no, supplier_invoice_date, supplier_invoice_total NULL, payment_type, gross, discount_total, net_total, extra_cost_total, tax_total, grand_total, status, notes)
`grn_lines` (id, grn_id, line_no, item_id, qty, supplier_price, discount_bp, unit_cost, landed_unit_cost, margin_bp, selling_price, update_price, previous_selling_price, value, label_qty, tax_code_id, stock_movement_id)
`grn_extra_costs` (grn_id, description, amount, payable_to SUPPLIER/OTHER/CASH, payee_supplier_id NULL, gl_account_id)
`purchase_returns` (id, number, business_date, supplier_id, original_grn_id NULL, reason, total, refund_type PAYABLE/CASH, status)
`purchase_return_lines` (id, return_id, grn_line_id NULL, item_id, qty, unit_cost, value, stock_movement_id)
`ap_entries` (append-only supplier payables rows: doc_type GRN / GRN_EXTRA_COST / GRN_REVERSAL / PURCHASE_RETURN, signed amount; `ap_allocations` holds settlements). Control account IC-4 checks Σ entries − Σ allocations against the GL `AP` balance.

## 7. Backend commands
`grn_new_draft`, `grn_save_draft`, `grn_calculate_line(price, discount, margin) → cost, selling`, `grn_validate`, `grn_post`, `grn_get/search/print`, `grn_reverse`, `purchase_return_from_grn`, `purchase_return_post/print`, `grn_register`.
`supplier_payables_get(supplier_id) → balance, open items` (Σ open `ap_entries` less allocations; visible to stock and payables roles).

## 8. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| GRN on credit | Inventory (landed) | Accounts payable; extra-cost payee / Cash |
| GRN cash | Inventory | Cash |
| Recoverable input tax (F17) | Input tax | Accounts payable |
| Purchase return | Accounts payable | Inventory ± Purchase price variance |

## 9. Acceptance criteria
- F13-AC-001 Price 500, discount 10 %, margin 35 % → cost 450.00; 607.5 → 607 → selling price 605.
- F13-AC-002 Cost 120, margin 25 % → 150. Cost 101, margin 30 % → 131.3 → 131 → 130.
- F13-AC-003 The second line takes its discount % and margin % from the first line.
- F13-AC-004 Posting a GRN creates layers, raises on-hand, raises the supplier balance by the grand total, and the journal balances.
- F13-AC-005 Returning 3 of a 10-unit GRN line uses that GRN's layer cost and lowers the supplier balance by 3 × cost.
- F13-AC-006 A duplicate supplier invoice no. for the same supplier gives a warning.
- F13-AC-007 An unknown code typed on a GRN line → quick-create (code, description, category, unit) → the line uses the new item and search finds it.

## 10. Implementation status (slice 11)
- Implemented: migration `0019_purchasing.sql`; domain pricing, totals, extra-cost allocation (largest remainder) and return variance in `sl_domain::purchasing`; GRN draft/validate/post/reverse/print/register in `sl_app::purchasing`; purchase returns in `sl_app::purchase_return`; supplier payables query; FIFO receipts with landed cost (`inventory::receive_landed`) and layer-first issue for linked returns.
- Price rules: `last_cost` is always set on GRN post; selling price and price history change only when the line's "update price" is set (requires `items.edit_price`). Reversing a GRN does not roll back item prices.
- Label quantity defaults to ceil(qty) in whole units. The first line's discount and margin default from the item's last supplier discount and the category default margin.
- Reversal is refused with `PAYMENT_ALLOCATED` when any payable from the GRN is settled, and with `STOCK_SOLD` when any received layer has been consumed.
- Deferred: tax engine (F17) stays off, tax lines post 0; dot-matrix GRN print (F19, plain text only for now); label job creation from GRN lines (F14); supplier payment and receipt allocation (F12 payments).
- Tests: `crates/sl-app/tests/purchasing.rs` (f13_ac_001..007, f13_br_001/002/004/005, f13_fr_008/010/012/020, f13_perm, f13_search).

