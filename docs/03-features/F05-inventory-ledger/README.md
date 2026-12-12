# F05 — Inventory Ledger, FIFO Costing, Stock Count & Adjustments

## 1. Purpose
Know at any moment how many of each item are on hand and what they cost, with a full movement history. Stock figures and movements can never disagree.

## 2. Actors
Storekeeper (counts, adjustment drafts), Manager/Owner (approve), system (postings from sales and purchases).

## 3. Concepts
- **Stock movement**: an immutable record with signed quantity, linked to its source document line.
- **On-hand** = Σ movement quantities. Cached in `stock_balances` and updated in the same transaction.
- **Cost layer**: created by every inbound movement at its unit cost. Outbound movements use up the oldest layers first (FIFO).
- **Unfunded issue**: when stock goes below zero (allowed with a warning), the uncovered quantity is costed at the item's last cost for now. The next inbound movement settles unfunded quantities first, and the cost difference is posted to cost of sales.

## 4. Functional requirements

### 4.1 Movements and balances
| ID | Requirement | Pri |
|---|---|---|
| F05-FR-001 | Every stock line of a posted document creates one movement: type (§4.5), signed quantity, unit cost, unit price (sales), source references, party name, user, business date. | M |
| F05-FR-002 | `stock_balances` holds quantity and FIFO value per item, updated in the posting transaction. | M |
| F05-FR-003 | Negative stock policy (`stock.negative_policy`, default WARN): an outbound movement that takes on-hand below zero returns a warning listing item, on-hand and shortfall. The user acknowledges and continues. BLOCK requires approval. | M |
| F05-FR-004 | Item stock history: date range, movements with running balance, cost, value and a link to each document. | M |
| F05-FR-005 | Movements are never edited or deleted. A void creates `REVERSAL` movements. | M |

### 4.2 FIFO costing
| ID | Requirement | Pri |
|---|---|---|
| F05-FR-010 | An inbound movement first settles unfunded issues (oldest first), then creates a cost layer for the remaining quantity. | M |
| F05-FR-011 | An outbound movement uses up layers oldest first (by layer date, then id). Each consumption is recorded; the movement's unit cost is the weighted cost used. | M |
| F05-FR-012 | Settling an unfunded issue posts the difference (actual − provisional cost) × qty between cost of sales and inventory. | M |
| F05-FR-013 | A sales return linked to an invoice line creates a layer at that line's issue cost. An unlinked return uses the item's last cost. | M |
| F05-FR-014 | A purchase return uses up the layers created by the referenced GRN first, then FIFO. Any difference against the GRN cost goes to purchase price variance. | M |
| F05-FR-015 | Stock valuation as at any past date. | M |

### 4.3 Stock count (also used for opening stock at go-live)
| ID | Requirement | Pri |
|---|---|---|
| F05-FR-020 | Create a count session. Scope: all items, category, make, bin location range, supplier or item list. The system quantity is snapshotted at start. | M |
| F05-FR-021 | Enter counts by scanning (+1 per scan, or scan + quantity) or in a grid sorted by bin location. Several counters can enter separate sheets that merge into the session. | M |
| F05-FR-022 | Variance review: system qty, counted qty, difference, value. Items not counted are listed and left unchanged unless the user chooses "set uncounted to zero". | M |
| F05-FR-023 | Posting (`stock.adjust.approve`) sets on-hand to the counted quantity with `COUNT_GAIN` / `COUNT_LOSS` movements. Gains create layers at last cost (editable); losses use FIFO. | M |
| F05-FR-024 | Movements posted after the snapshot are included: difference = counted − (snapshot + movements since). | S |
| F05-FR-025 | **Opening count** mode (go-live): system qty is 0; each line takes a quantity and unit cost (default: item last cost); posting creates `OPENING` movements, layers and the opening inventory journal. Allowed once per item; repeats need Owner approval. | M |
| F05-FR-026 | Count sheets print in bin-location order, with or without system quantity. | M |

### 4.4 Stock adjustments
| ID | Requirement | Pri |
|---|---|---|
| F05-FR-030 | Adjustment document: reason (DAMAGED, LOST, FOUND, WARRANTY_REPLACEMENT, OWN_USE, OTHER), lines (item, ± qty, unit cost for increases), note. | M |
| F05-FR-031 | Storekeeper creates a draft; Manager/Owner posts it. | M |

### 4.5 Movement types
| Type | Sign | Source | Cost |
|---|---|---|---|
| `OPENING` | + | Opening count | entered |
| `GRN` | + | F13 | GRN landed cost |
| `PURCHASE_RETURN` | − | F13 | GRN layer / FIFO |
| `SALE` | − | F06 | FIFO |
| `SALE_RETURN` | + | F07 | original issue cost / last cost |
| `COUNT_GAIN` / `COUNT_LOSS` | ± | Count | last cost / FIFO |
| `ADJUST_IN` / `ADJUST_OUT` | ± | Adjustment | entered / FIFO |
| `REVERSAL` | ∓ | Void | mirror of original |

## 5. Business rules
- F05-BR-001 On-hand = Σ movement quantities. There is no other stored quantity.
- F05-BR-002 Movement quantity ≠ 0. Non-stock items never move.
- F05-BR-003 FIFO order = layer date, then layer id.
- F05-BR-004 Back-dated postings use layers in posting order; history is not re-costed.
- F05-BR-005 A count sets the quantity; an adjustment changes it by a delta.
- F05-BR-006 Sales are not blocked during a count (F05-FR-024 handles the overlap).

## 6. Screens
Item stock history · Stock valuation · Count sessions (list, entry, scan mode, variance, post, print) · Adjustments (list, entry, approve).

## 7. Data
`stock_movements` (id, item_id, business_date, type, qty, unit_cost, total_cost, unit_price NULL, source_type, source_id, source_line_id, party_name, user_id, reversal_of_id NULL, created_at)
`stock_balances` (item_id PK, qty, value, last_in_date, last_out_date)
`cost_layers` (id, item_id, business_date, source_movement_id, unit_cost, qty_in, qty_remaining)
`cost_layer_consumptions` (id, movement_id, layer_id NULL, qty, unit_cost, is_unfunded, settled_by_layer_id NULL, settled_at NULL)
`stock_counts` (id, number, scope_json, mode NORMAL/OPENING, status DRAFT/COUNTING/POSTED/CANCELLED, snapshot_at, posted_at, posted_by)
`stock_count_lines` (count_id, item_id, system_qty, counted_qty NULL, unit_cost NULL, counted_by, note)
`stock_adjustments` (id, number, business_date, reason, status, note, approved_by) · `stock_adjustment_lines` (adjustment_id, item_id, qty, unit_cost NULL, note)

## 8. Backend commands
`stock_on_hand(item_ids)`, `stock_history(item_id, from, to)`, `stock_valuation(as_of, filters)`, `stock_count_create/add_lines/scan/get/variance/post/cancel/print`, `stock_adjustment_create/update/post`, `stock_integrity_check`.
Internal (used inside other services' transactions): `Inventory::issue`, `Inventory::receive`, `Inventory::reverse`.

## 9. Accounting entries
| Event | Debit | Credit |
|---|---|---|
| Sale | Cost of sales | Inventory |
| Sale return (restock) | Inventory | Cost of sales |
| GRN | Inventory | Accounts payable / Cash (F13) |
| Count / adjustment loss | Stock write-off | Inventory |
| Count / adjustment gain | Inventory | Stock gain |
| Opening count | Inventory | Opening balance equity |
| Unfunded settlement | Cost of sales ↔ Inventory (by sign) | |

## 10. Acceptance criteria
- F05-AC-001 Layers 5 @ Rs 100 then 5 @ Rs 120; sell 7 → cost Rs 740; remaining layer 3 @ Rs 120.
- F05-AC-002 On-hand 2, policy WARN, sell 3 → warning; after acknowledging, on-hand −1 with 1 unfunded at last cost Rs 120. Receive 10 @ Rs 130 → Rs 10 correction posted; layer remaining 9.
- F05-AC-003 System 10, counted 8 → `COUNT_LOSS` −2 at FIFO cost; on-hand 8.
- F05-AC-004 Killing the process mid-posting leaves no movement and no balance change.
- F05-AC-005 After 10,000 random operations, `stock_integrity_check` reports no differences.
