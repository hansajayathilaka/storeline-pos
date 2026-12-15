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
| F05-FR-003 | Negative stock policy (`stock.negative_policy`, default WARN): an outbound movement that takes on-hand below zero returns a warning listing item, on-hand and shortfall. The user acknowledges and continues. BLOCK requires a `stock.adjust.approve` approval token for the document (an adjustment, a count or a purchase return); without it the call returns `APPROVAL_REQUIRED`. | M |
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
| F05-FR-023 | Posting (`stock.adjust.approve`, Manager and Owner) sets on-hand to the counted quantity with `COUNT_GAIN` / `COUNT_LOSS` movements. Gains create layers at last cost (editable); losses use FIFO. The count is dated on the day it posts (`business_date` on the post request, default today): the day it was started does not decide the period. | M |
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

## 11. Implementation status (slice 10)

Implemented in migration `0018_stock_ledger_core.sql`, `sl-domain::stock`, `sl-app` (`inventory` engine, `stock_count`, `stock_adjust`, `stock_reports`) and the `stock_history`, `stock_valuation`, `stock_integrity_check`, `stock_count_*` and `stock_adjustment_*` commands in `sl-contract::stock`.

- **Value model:** `stock_balances.value_e4` holds the exact value (cents × 10⁴). `value` is that value rounded to cents. Each movement's `total_cost` is the change of the rounded value, so the cents of an item's movements add up to its balance (IC-9).
- **Unfunded issues (F05-FR-011/012):** an issue beyond the layers costs the unfunded part at the item's last cost. A later receipt settles the oldest owed quantity at its actual cost. The settlement is a row in `unfunded_settlements` and a journal (`STOCK_SETTLEMENT`): Dr or Cr `STOCK.COST` against `STOCK.INVENTORY`, by sign.
- **Negative stock (F05-FR-003, setting `stock.negative_policy`):** `WARN` (default) returns `VALIDATION` with warning `NEGATIVE_STOCK` (key `NEGATIVE_STOCK:<item_id>`) until acknowledged. `BLOCK` returns `APPROVAL_REQUIRED` until a `stock.adjust.approve` token is given for the adjustment. `ALLOW` is silent. Nothing is written before the check.
- **Reversal (F05-FR-005):** a reversal of an issue restocks the layers it consumed, at their original cost and date. A reversal of a receipt takes the quantity back from its own layer. Two cases are refused with `CONFLICT` (details `reason`): an issue that left stock unfunded (`UNFUNDED_REVERSAL`) and a receipt that settled unfunded issues (`SETTLED_REVERSAL`). Both need the spec's deferred follow-up.
- **Stock counts (F05-FR-020..025):** the scope is snapshotted into lines at creation, in bin order then code. An opening count snapshots zero. Posting sets each counted item to its counted quantity: a gain is `COUNT_GAIN` at the entered or last cost, a loss is `COUNT_LOSS` taken FIFO, and an opening count posts `OPENING`. Uncounted lines are kept, or zeroed with `uncounted = ZERO`. The variance preview values losses at the same FIFO cost the posting uses. A count never takes stock below zero. Posting allocates the `CNT-` number and posts one journal per changed item. The count is `POSTED` (immutable) or `CANCELLED`.
- **Opening count once (F05-BR-004):** the first opening count of an item needs no approval. A repeat needs `stock.opening.approve` (Owner, an owner-only permission per F01-BR-005), bound to the item and consumed when the line is entered. Holders of the permission need no token. Posting any count, opening or not, needs `stock.adjust.approve`.
- **Adjustments (F05-FR-030/031):** `stock.adjust` drafts (Storekeeper, Manager, Owner). `stock.adjust.approve` posts (Manager, Owner). Reasons: `DAMAGED`, `LOST`, `FOUND`, `WARRANTY_REPLACEMENT`, `OWN_USE`, `OTHER`. A draft has one line per item, with a non-zero signed quantity. Posting allocates the `ADJ-` number and posts one journal per line.
- **FIFO core (`sl_domain::fifo`):** `allocate` consumes oldest first by `(date, id)`; `allocate_in_order` consumes in the order given, which is how F05-FR-014 puts a GRN's own layers first. Cost overflow is an error (`FifoError::Overflow`), never a saturated value.
- **Permissions:** `stock.view` (history, valuation, integrity check, count and adjustment reads). Cost and value fields are hidden without `items.view_cost` (SEC-009).
- **Valuation (F05-FR-015):** as of a date, from movements dated on or before it.
- **Integrity:** IC-6 is now the GL inventory control check. IC-9 to IC-11 are the stock-ledger checks. All are run by `check_db` and by `stock_integrity_check`.

Tests: `crates/sl-app/tests/stock.rs` (18 service tests, spec ids in names), unit and property tests in `sl-domain::stock`, schema and permission-matrix tests in `sl-infra-sqlite`, and integrity tests in `sl-testkit`.

Coverage notes against §10:
- F05-AC-004 is covered by a rollback test: a count post into a closed period fails with `PERIOD_CLOSED`, and the stock, number and status changes are all undone. It does not kill a process mid-write.
- F05-AC-005 is covered by a fixed mixed sequence of receipts, issues, a count, an adjustment and journal balance checks. The 10,000-operation randomised run is not in the suite yet.

### Deferred (not in slice 10)
- GRN posting (F13) and purchase returns: the `movement_lines` helpers and the `GRN` source are ready, but no GRN document calls them yet.
- Sales integration (F06) and sale returns (F07): the sale shape is covered by `movement_lines`, but the sale document does not post yet. The F06 `BLOCK` approval flow is not built.
- Reversal of an issue that left unfunded stock, and of a receipt that settled unfunded issues (refused above).
- Count sheet printing (F05-FR-026).
- The randomised 10,000-operation run for F05-AC-005.

## 12. Review fixes (slice 13)

- A stock adjustment or count checks its period before it writes any movement, so a zero-value line in a closed period is refused too: a zero-value line posts no journal, and the journal was the only place the period was checked (F05-FR-031, F05-FR-023, F16-FR-011).
- Tests: `crates/sl-app/tests/stock.rs` (`f05_fr_031_a_zero_value_adjustment_into_a_closed_period_is_refused`, `f05_fr_023_a_zero_value_count_into_a_closed_period_is_refused`).
