# F14 — Price Tags & Barcode Labels

## 1. Purpose
Print item labels after goods are received, or on demand. Labels show the item, its bin location, its selling price and cost in coded form (price code), and optionally a barcode for fast scanning.

## 2. Actors
Storekeeper, Cashier, Manager.

## 3. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F14-FR-001 | Create a label job from a posted GRN (lines × label qty), a selection of items, a stock count, or the price change report. | M |
| F14-FR-002 | Label templates use these fields: item code, description, make, part no., vehicle model, bin location, supplier short name, selling price, **coded selling price**, **coded cost**, barcode (EAN-13 / Code 128), shop name, date received. | M |
| F14-FR-003 | Built-in templates: **Dot-matrix tag sheet** (5 tags across, 4 text lines: item code / coded selling price `/` coded cost / vehicle model and supplier / shop name and bin location; no barcode); **A4 label sheet** (configurable rows, columns, margins and label size; with barcode); **Thermal 80 mm** (one label per row; with barcode). | M |
| F14-FR-004 | Partly used sheets: the user picks the first free position on a sheet preview; the default is the position after the last job printed with that template. | M |
| F14-FR-005 | Price code: setting `labels.price_code_key` holds 10 distinct letters for digits 0–9 (default `BTUSHARIDK`). Only the Owner can see or change it. | M |
| F14-FR-006 | Preview before printing; reprint any past job. | M |
| F14-FR-007 | Items without a barcode get an internal one generated automatically when a barcode template is used. | M |
| F14-FR-008 | Decode helper (Owner/Manager): type a code to see the amount. | C |
| F14-FR-009 | Limits: at most 1,000 labels per item line and 5,000 per job. | M |
| F14-FR-010 | The start position is a position on the sheet (1 to the positions per sheet; a roll has none). A job larger than the free positions continues on further sheets (dot-matrix: next sheet after a form feed; A4: next page); no label is dropped. The preview shows the sheet count; the next free position wraps to the last sheet. The A4 preview is one SVG document with every page stacked; each page prints as its own document. | M |
| F14-FR-011 | A job prints once. Printing sends the output to the printer or print folder; only when that succeeds is the job marked printed, the sheet position advanced and the print logged as done. A failed delivery changes nothing and is logged as failed. Printing a printed job again is a reprint: it lays out from the start position the job was printed at and does not move the sheet position. | M |
| F14-FR-012 | A template layout is checked when saved: the values the printout relies on (positions per sheet, rows, columns, widths, lines per tag) must be present or defaulted and within sensible limits. | M |

## 4. Business rules
- F14-BR-001 code(n) = each digit of trunc(n) replaced by its letter in the key.
- F14-BR-002 Coded selling price = code(retail_round(trunc(selling price))); coded cost = code(trunc(unit cost)).
- F14-BR-003 Dot-matrix templates are text-only (no barcodes).

## 5. Screens
Label job (source, grid of item/qty, template, start position) · Template editor · Sheet position picker · Job history.

## 6. Data
`label_templates` (id, name, kind DOT_MATRIX/A4_SHEET/THERMAL, layout_json, version, is_builtin, is_default, is_active)
`label_jobs` (id, created_at, user_id, template_id, source_type, source_id, start_position, total_labels, printed_at, printer_profile_id, status DRAFT/PRINTED/FAILED, requested_start_position)
`label_job_lines` (job_id, line_no, item_id, qty, printed_values_json)
`label_sheet_state` (template_id PK, next_position)

`layout_json` keys by template kind:

- **DOT_MATRIX** (tag sheet): `printer_columns` (136), `condensed` (true), `tags_across` (5), `tag_width` (27), `gutter` (0), `lines_per_tag` (4), `row_pitch_lines` (6), `top_margin_lines` (0), `positions_per_sheet`. The four tag lines are item code / coded selling `coded cost` / vehicle model + supplier short name / shop name + bin location.
- **A4_SHEET**: `rows`, `columns`, `margins_mm` `[top, right, bottom, left]`, `label_width_mm`, `label_height_mm`, `fields` (list of `code`, `description`, `selling_price`, `barcode`), `barcode` (bool).
- **THERMAL**: `width_chars` (42 or 48), `fields` (as A4), `barcode` (bool).

## 7. Backend commands
`labels_job_from_grn`, `labels_job_from_items`, `labels_preview`, `labels_print(job, printer_profile, start_position)`, `labels_reprint`, `label_templates_*`, `labels_decode` (permission).

## 8. Acceptance criteria
- F14-AC-001 Selling price 605, cost 450 → dot-matrix line 2 reads `RBA/HAB`.
- F14-AC-002 Selling price 607 → retail-rounded to 605 → `RBA`.
- F14-AC-003 Sheet with 12 positions used → the next job starts at position 13.
- F14-AC-004 A cashier cannot see or change the price code key.
- F14-AC-005 A dot-matrix job of 10 tags starting at position 50 on a 55-position sheet prints 6 tags on sheet 1 and 4 on sheet 2; the next job starts at position 5.
- F14-AC-006 An A4 job starting at position 13 leaves the first 12 cells empty; one starting at 23 of 24 continues on a second page.
- F14-AC-007 If the printer output fails, the job stays unprinted and the next free position does not change.

## 9. Implementation status (slice 15)
- Built: migration `0025_documents_print_labels.sql` adds `label_jobs.requested_start_position` (the start position given when the job is made; NULL uses the sheet state at print time, F14-FR-004).
- `labels_job_from_grn` (F14-FR-001): from a posted GRN only. Each GRN line defaults to its label quantity; optional per-line overrides (0 leaves a line out). The GRN is read, never changed. A draft GRN is refused. Quantity caps apply: at most 1,000 per line and 5,000 per job (F14-FR-009).
- Printing uses the shared F19 pipeline: a job prints once, a failed delivery changes nothing and is logged as `FAILED` (F14-FR-011). Requested start positions are checked against the sheet (F14-FR-004).
- Tests: `sl-app/tests/documents_print.rs` (`f14_fr_001_*`, `f14_fr_004_*`, `f14_fr_006_*`, `f14_fr_009_*`) and the existing `sl-app/tests/print_labels.rs` and goldens (F14-AC-001..007 remain green).
- Deferred: label jobs from a stock count (F14-FR-001) and from the price change report (F14-FR-001), which need those sources built first; the template editor screen; F14-FR-008 decode helper screen (backend `labels_decode` only).

