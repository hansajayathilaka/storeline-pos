# F04 — Item Catalogue, Barcodes & Search

## 1. Purpose
Maintain the catalogue of parts and products. Find any item in under a second by code, barcode, part number, description, make, category, vehicle or bin location.

## 2. Actors
Storekeeper, Manager, Owner (edit); Cashier (search; sees selling price and on-hand).

## 3. Functional requirements

| ID | Requirement | Pri |
|---|---|---|
| F04-FR-001 | Create, edit and deactivate items with the fields in §6. Code and description are mandatory; code is unique. | M |
| F04-FR-002 | Code suggestion for new items: vehicle type letter (M motorcycle, T three-wheeler, G general) + category short code + model short code + sequence (e.g. `MCCO DI135 04`). The user can edit it. | S |
| F04-FR-003 | Unit of measure per item; decimal quantities only if the unit allows them. | M |
| F04-FR-004 | One or more barcodes per item (manufacturer EAN/UPC or internal). An internal EAN-13 is generated on request (prefix `2` + item id + check digit). Barcodes are unique. | M |
| F04-FR-005 | Fitments: the vehicle models the item fits; "all models" of a brand; or universal. | M |
| F04-FR-006 | Equivalent items (two-way link); search results show equivalents with their stock. | S |
| F04-FR-007 | Pricing: selling price, optional minimum price, last cost (maintained by purchases), margin %, last supplier discount %. Price edits need `items.edit_price`; every change is kept in the price history. | M |
| F04-FR-008 | Reorder level, reorder quantity, preferred supplier. | M |
| F04-FR-009 | Item card: on-hand, FIFO value, last 5 purchases, last 5 sales, average monthly sales (6 months). Cost data only with `items.view_cost`. | M |
| F04-FR-010 | Search (`F3` from anywhere): matches the start of the code, the exact barcode, part number and all words in description, make, category, vehicle and bin location. Filters: category, make, vehicle, in-stock only. Barcode-scanner input is detected automatically. | M |
| F04-FR-011 | Non-stock items (`is_stock = false`) for services and labour. A built-in "Sundry" item allows a typed description and price on documents. | M |
| F04-FR-012 | Bulk price update by category, make or supplier (% or amount, optional retail rounding) with a preview before applying. | S |
| F04-FR-013 | Item import/export in CSV format. | S |
| F04-FR-014 | Deactivated items cannot be sold or received; a warning is shown if the item still has stock. | M |
| F04-FR-015 | Duplicate check on the same part number + make, or a barcode already in use. | S |

## 4. Business rules
- F04-BR-001 Item code: 1–20 characters, upper-case, spaces allowed, unique.
- F04-BR-002 Selling price ≥ 0; minimum price ≤ selling price when set.
- F04-BR-003 Last cost changes only through goods receiving, purchase returns and the opening stock count; a manual change needs Owner approval: an approval of action `items.last_cost.approve` (held by the Owner role only), issued for that item to the user making the change. An Owner makes the change directly.
- F04-BR-004 Selling price 0 means the price is entered at sale time.
- F04-BR-005 Non-stock items never create stock movements.

## 5. Screens
Item list (search, filters, column chooser, export) · Item edit (tabs: General, Pricing, Fitments & Equivalents, Barcodes, Stock) · Item search popup · Bulk price update.

## 6. Data
`items`
| Column | Type | Notes |
|---|---|---|
| id | INTEGER PK | |
| code | TEXT UNIQUE | |
| part_no | TEXT | manufacturer part number |
| description | TEXT | up to 80 |
| make_id, category_id, country_id | FK NULL | |
| unit | FK units | |
| is_stock | INTEGER | |
| bin_location | TEXT | |
| selling_price, min_price | INTEGER cents | |
| last_cost | INTEGER cents | after supplier discount |
| last_supplier_discount_bp, margin_bp | INTEGER | |
| preferred_supplier_id, last_supplier_id | FK NULL | |
| reorder_level, reorder_qty | INTEGER thousandths | |
| tax_code_id | FK NULL | F17 |
| notes | TEXT | |

`item_barcodes` (id, item_id, barcode UNIQUE, kind, is_primary)
`item_fitments` (item_id, vehicle_brand_id, vehicle_model_id NULL = all models, is_universal)
`item_equivalents` (item_id_a, item_id_b, note)
`item_price_history` (item_id, changed_at, changed_by, field, old_value, new_value, source)
`items_fts` (FTS5: code, part_no, description, make, category, vehicles, bin_location, barcodes)

## 7. Backend commands
`items_search`, `items_get(id|code|barcode)`, `items_create`, `items_update`, `items_deactivate`, `items_card`, `items_generate_barcode`, `items_bulk_price_preview/apply`, `items_import_csv`, `items_export_csv`, `items_suggest_code`.

## 8. Acceptance criteria
- F04-AC-001 Typing `clutch di135` finds `MCCO DI135 04` in under 100 ms with 20,000 items.
- F04-AC-002 Scanning a barcode in the invoice item field adds the line directly.
- F04-AC-003 An item fitted to "Bajaj / all models" appears when filtering by any Bajaj model.
- F04-AC-004 A cashier's item card hides cost and margin.
- F04-AC-005 Two items cannot share a barcode.
