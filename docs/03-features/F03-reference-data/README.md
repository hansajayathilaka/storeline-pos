# F03 — Reference Lists

## 1. Purpose
Maintain the lookup lists used to classify items and record payments.

## 2. Actors
Owner, Manager, Storekeeper (edit); all users (read).

## 3. Lists

| List | Fields |
|---|---|
| Category | name, parent category (optional, 2 levels), default margin % (optional) |
| Make (part brand) | name |
| Vehicle brand | name (e.g. Bajaj, TVS, Honda) |
| Vehicle model | brand, name (e.g. Bajaj / Discover 125) |
| Country of origin | name |
| Unit of measure | code, name, allows decimals (PCS, SET, PAIR, L, M, KG) |
| Bank | code, name (Sri Lankan licensed banks seeded) |

## 4. Functional requirements

| ID | Requirement | Pri |
|---|---|---|
| F03-FR-001 | Create, edit and deactivate entries in each list. Lists are sorted and searchable. | M |
| F03-FR-002 | Items reference list entries by id, so a rename shows everywhere. | M |
| F03-FR-003 | An entry in use can be deactivated (hidden from pick-lists) but not deleted. Unused entries can be deleted. | M |
| F03-FR-004 | **Merge** duplicates: all references move to the target entry and the source is deactivated; recorded in the audit trail. | S |
| F03-FR-005 | Duplicate warning when a new name matches an existing one, ignoring case, spaces and punctuation. | S |
| F03-FR-006 | Quick-add from the item screen. | S |

## 5. Business rules
- F03-BR-001 Names unique within a list (case-insensitive); trimmed; stored upper-case for category, make and vehicle model.
- F03-BR-002 A vehicle model's name is unique within its brand.
- F03-BR-003 A vehicle model merges only into a model of the same brand. A cross-brand merge is refused with `CONFLICT` (reason `BRAND_MISMATCH`), because a fitment's brand is part of the fitment and must not change by a merge.

## 6. Screens
One list maintenance screen with a list selector and an editable grid. `Ins` add, `F5` save, `Ctrl+M` merge.

## 7. Data
`categories` (id, name, parent_id NULL, default_margin_bp NULL, is_active)
`makes` (id, name, is_active) · `vehicle_brands` (id, name, is_active) · `vehicle_models` (id, brand_id, name, is_active, UNIQUE(brand_id, name))
`countries` (id, name) · `units` (code PK, name, allows_decimal) · `banks` (id, code, name, is_active)

## 8. Backend commands
`refdata_list(kind, query, include_inactive)`, `refdata_create`, `refdata_update`, `refdata_deactivate`, `refdata_merge(kind, source_id, target_id)`, `refdata_usage(kind, id)`.

## 9. Acceptance criteria
- F03-AC-001 Renaming a category changes the name on all its items.
- F03-AC-002 Deleting a make in use is refused; once deactivated it is hidden from pick-lists but still shown on existing items.
- F03-AC-003 Merging two categories moves every item to the target.
