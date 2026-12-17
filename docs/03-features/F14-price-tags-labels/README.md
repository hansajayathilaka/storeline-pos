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
`labels_job_from_grn`, `labels_job_from_count` (posted stock count), `labels_job_from_price_change` (period, F18 report rows), `labels_job_from_items`, `labels_preview`, `labels_print(job, printer_profile, start_position)`, `labels_reprint`, `label_templates_list`, `label_templates_create` (idempotent), `label_templates_update`, `labels_decode` (Owner or Manager), `stock_count_list` (F05 list, the count picker). The price code key is the setting `labels.price_code_key` (F02 catalogue, owner-only).

## 8. Acceptance criteria
- F14-AC-001 Selling price 605, cost 450 → dot-matrix line 2 reads `RBA/HAB`.
- F14-AC-002 Selling price 607 → retail-rounded to 605 → `RBA`.
- F14-AC-003 Sheet with 12 positions used → the next job starts at position 13.
- F14-AC-004 A cashier cannot see or change the price code key.
- F14-AC-005 A dot-matrix job of 10 tags starting at position 50 on a 55-position sheet prints 6 tags on sheet 1 and 4 on sheet 2; the next job starts at position 5.
- F14-AC-006 An A4 job starting at position 13 leaves the first 12 cells empty; one starting at 23 of 24 continues on a second page.
- F14-AC-007 If the printer output fails, the job stays unprinted and the next free position does not change.

## 9. Implementation status (slice 19)
- Built (backend): migration `0025_documents_print_labels.sql` (`label_jobs.requested_start_position`) and `0037_label_template_default.sql` (one default template, a partial unique index). Job sources: a posted GRN (F14-FR-001, slice 15), a posted stock count (`labels_job_from_count`: each line defaults to the counted whole units, fractions dropped, a line under one unit left out; a count above 1,000 units of one item needs a line quantity), the price change report for a period (`labels_job_from_price_change`: every item in the F18 price change rows in `from..=to`, once each, `qty_per_item` labels each, default 1) and items. A draft count, a reversed or non-date period and an empty period are refused. Quantity caps (F14-FR-009) and the start position check run before any write.
- Built (templates): `label_templates_create` (idempotent) and `label_templates_update`. A layout is completed from the kind's defaults, then the stored layout, then the request, and checked: a key the renderer does not read is refused, `fields` must be from code, description, selling_price and barcode, and the numbers must be in the ranges of F14-FR-012. A changed name or layout bumps `version`; an unchanged save does not. Choosing a new default clears the old one. Built-in templates are edited in place and versioned like any other. A template is not deleted or deactivated: the spec does not ask for it.
- Built (barcodes): a barcode template gives each item without a barcode an internal EAN-13, kept on the item (F14-FR-007); dot-matrix tags stay text only (F14-BR-003).
- Built (decode): `labels_decode` reads a code with the current key (F14-FR-008) for the Owner and a Manager; a cashier or a storekeeper is refused. The key is the Owner-only setting; the server hides it from other roles and refuses their change (F14-FR-005, F14-AC-004).
- Built (UI): the Labels screen picks the source (goods received note, stock count, price changes for a period, or one item with its label quantity), the template, and the start position; it previews, prints (F8), decodes (F6, Owner or Manager) and opens the template editor (F7, `settings.edit`). The template editor saves a template's name, kind (new templates only), default flag and the layout keys of its kind, with the client checks shown as a list. The Settings screen shows the price code key with its hint (Owner only; the server decides).
- Tests: `sl-app/tests/labels_sources.rs` (count and price change sources, template create and versioning, barcodes, decode and key access, the stock count list); `sl-app/tests/print_labels.rs` and `documents_print.rs` (F14-AC-001..007, F14-FR-006 and 009 still green); UI: `BridgeLabels.test.ts`, `translate-labels.test.ts`, `coverage.test.ts`, `labels.template.test.ts` (form, layout keys, source choice).
- Live check: see [dev-environment.md](../../04-plan/dev-environment.md) (F14 labels live check).
- Printing (F19 completion): a label job goes to its printer profile through the same output sink as documents. A dot-matrix or thermal label stream goes to the Windows spooler as RAW on Windows and to the print folder elsewhere; an A4 sheet stays SVG (the PDF engine serves documents, F19 §9). The job's printer profile is checked when the job prints (F19-FR-009).
- Deferred (not built): a job history screen and a reprint from it (the command `labels_reprint` exists but no screen calls it); several items in one label job from the screen (the screen takes one item; the backend takes a list); per-line quantity editing for a GRN or a count source on the screen (the backend takes overrides by line); a template delete or deactivate (not in the spec).
