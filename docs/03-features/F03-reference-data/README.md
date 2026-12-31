# F03 — Reference Lists

## 1. Purpose
Maintain the lookup lists used to classify items and record payments.

## 2. Actors
Owner, Manager, Storekeeper (edit); all users (read).

## 3. Lists

| List | Fields |
|---|---|
| Category | name, short code (optional, used in item code suggestions), parent category (optional, 2 levels), default margin % (optional) |
| Make (part brand) | name |
| Vehicle brand | name (e.g. Bajaj, TVS, Honda) |
| Vehicle model | brand, name (e.g. Bajaj / Discover 125), type (motorcycle or three-wheeler), short code (optional, used in item code suggestions) |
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
| F03-FR-006 | Quick-add from the item screen: a make, category, vehicle brand or vehicle model can be added without leaving the item form. The new entry is selected and nothing already typed is lost. | S |
| F03-FR-007 | Reactivate a deactivated entry. It returns to pick-lists with its name and references unchanged. | M |
| F03-FR-008 | Makes, Categories and Vehicles each have their own maintenance screen in the Master data menu. The Vehicles screen maintains brands and their models together: one Add dialog takes the brand and the model, and a brand not yet in the list is created with that model. | M |
| F03-FR-009 | A change to a list shows in pick-lists on the same PC the next time a screen opens, without signing in again. | M |

## 5. Business rules
- F03-BR-001 Names unique within a list (case-insensitive); trimmed; stored upper-case for category, make and vehicle model.
- F03-BR-002 A vehicle model's name is unique within its brand.
- F03-BR-003 A vehicle model merges only into a model of the same brand. A cross-brand merge is refused with `CONFLICT` (reason `BRAND_MISMATCH`), because a fitment's brand is part of the fitment and must not change by a merge.
- F03-BR-004 Editing a vehicle model's brand corrects the model itself, so every fitment of that model takes the new brand and the item search is refreshed, in the same transaction. An item that then has both "all models" of a brand and one of its models keeps only "all models" (F04-BR-006); the same applies after two brands are merged. The audit entry records the old and new brand and the number of fitments changed and removed.
- F03-BR-005 A category short code is unique. A repeated one is refused with `CONFLICT` (reason `DUPLICATE`, field `short_code`) and the entry that holds it.
- F03-BR-006 Models of a deactivated brand are hidden from pick-lists. The models themselves stay active and return with the brand.
- F03-BR-007 A new name that matches a deactivated entry is refused as a duplicate. The screen offers to reactivate the existing entry instead.
- F03-BR-008 A bank named by a cheque or a payment cannot be merged into another, because posted records keep the bank they were recorded with; the merge is refused with `CONFLICT` (reason `IN_HISTORY`). Bank accounts move with a merge. A bank with accounts, cheques or payments is in use.

## 6. Screens
**Makes**, **Categories** and **Vehicles** (Master data menu; needs `items.edit`). Each has a search box, a "show inactive" switch and a table; adding and editing open a dialog.

- Makes: name, status.
- Categories: name, short code, parent, default margin %, status.
- Vehicles: two panes. Brands on the left (first row "All brands"), the models of the selected brand on the right with type, short code and status. `←` `→` move between the panes; the keys below act on the focused pane.

| Key | Action |
|---|---|
| `Ins` | Add (on Vehicles, always a model; typing a new brand name adds the brand too) |
| `Enter` | Edit the selected entry |
| `F5` | Save in a dialog; refresh on the list |
| `F7` | Deactivate or reactivate |
| `Ctrl+Del` | Delete (unused entries only) |
| `Ctrl+M` | Merge into another entry |
| `Alt+F` | Search box |

Deactivate, delete and merge first show how many records use the entry and ask for confirmation. Countries, units and banks share one maintenance screen (Master data menu; needs `items.edit`) with a list selector and the same keys. Units show code, name and whether decimals are allowed; a unit's code cannot change. Banks show code and name.

The Vehicles screen and its menu entry are hidden while `modules.vehicles` is off (F02 §4.1). The entries are kept.

## 7. Data
`categories` (id, name, short_code NULL UNIQUE, parent_id NULL, default_margin_bp NULL, is_active)
`makes` (id, name, is_active) · `vehicle_brands` (id, name, is_active) · `vehicle_models` (id, brand_id, name, short_code NULL, vehicle_type M/T, is_active, UNIQUE(brand_id, name))
`countries` (id, name) · `units` (code PK, name, allows_decimal) · `banks` (id, code, name, is_active)

## 8. Backend commands
`refdata_list(kind, query, include_inactive)`, `refdata_create`, `refdata_update`, `refdata_deactivate`, `refdata_reactivate`, `refdata_delete`, `refdata_merge(kind, source, target)`, `refdata_usage(kind, key)`. Every command that writes needs `items.edit`.

## 9. Acceptance criteria
- F03-AC-001 Renaming a category changes the name on all its items.
- F03-AC-002 Deleting a make in use is refused; once deactivated it is hidden from pick-lists but still shown on existing items.
- F03-AC-003 Merging two categories moves every item to the target.
- F03-AC-004 Deactivate make `NGK`, then add `ngk`: the add is refused and reactivation is offered. After reactivating, `NGK` is back in the pick-list and its items are unchanged.
- F03-AC-005 A model with fitments on 3 items moves from brand TVS to Bajaj: all 3 fitments show Bajaj, a search for `bajaj` finds the items, and a search by TVS no longer does.
- F03-AC-006 Deactivating brand Yamaha removes its models from the item form's vehicle list; items already fitted to them still show them.
- F03-AC-007 A make added on the Makes screen can be chosen on the item form in the same session.
- F03-AC-008 A second category with short code `BRK` is refused with a message naming the category that holds it.
- F03-AC-009 A cashier has no Makes, Categories or Vehicles entry in the menu, and the write commands answer `FORBIDDEN`.
- F03-AC-010 Add, edit, deactivate, reactivate, merge and delete all work without a mouse on the three screens.
