# F19 — Printing & Document Layouts

## 1. Purpose
Print every document on the shop's printers — dot-matrix (text mode), 80 mm thermal receipt, A4/A5 — and to PDF, using editable templates.

## 2. Actors
All users who post or reprint documents; Owner (templates, printer set-up).

## 3. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F19-FR-001 | Printer profiles (F02): **Dot-matrix text** (ESC/P raw; 80/100/136 columns; lines per page; condensed and double-width codes), **Thermal 80 mm** (ESC/POS raw; 42/48 characters; paper cut; cash drawer kick), **A4**, **A5** (rendered to PDF, then printed), **PDF** (save to file). | M |
| F19-FR-002 | Default printer profile per document type, with a per-user override; choose another at print time with `F8`. | M |
| F19-FR-003 | Templates per document type and printer kind: invoice, tax invoice, sales return, quotation/proforma, insurance claim bill, receipt, GRN, purchase return, payment vouchers (supplier, commission, general), bank deposit slip, customer statement, stock count sheet, labels (F14), reports (F18). | M |
| F19-FR-004 | Built-in dot-matrix invoice template: 100 columns, 30 item lines per page with a "continued" marker; header with shop name, address, phone and tagline from the company profile; title (INVOICE / SALES RETURN); customer name and address; invoice no.; cashier; date and time; columns item code, description (with make), qty, unit price, amount; totals. | M |
| F19-FR-005 | Thermal receipt template: optional logo, shop header, invoice no., date/time, cashier, customer, lines (description, qty × price, amount), discounts, total, payments, change, footer (return policy), barcode/QR of the invoice no. for return lookup. | M |
| F19-FR-006 | A4/A5 templates with logo, table layout, "page X of Y", and signature lines where needed (GRN: "Checked by" / "Received by"; vouchers: "Approved by" / "Received by"). | M |
| F19-FR-007 | Template editor: Owner edits header/footer text and shows/hides fields; advanced mode edits template source (HTML with placeholders for A4/A5/thermal; fixed-width text for dot-matrix). Templates are versioned; preview with sample data. | S |
| F19-FR-008 | Copies per document type (default: cash invoice 1, credit invoice 2). Reprints are marked "COPY" with a reprint count. | M |
| F19-FR-009 | Print log: document, template version, printer, user, time, copy no. A failed delivery returns `PRINT_FAILED` with a safe message and logs a `FAILED` row, marked as a reprint when it was one. | M |
| F19-FR-010 | Printing never blocks or undoes posting. Failures show a retry dialog; any document can be reprinted at any time. | M |
| F19-FR-011 | Open the cash drawer on cash payment (setting). | S |
| F19-FR-012 | Share PDF by email or WhatsApp. | W |

## 4. Rendering
`sl-infra-print` provides `render(document_view, template, kind) → bytes` and `send(bytes, profile)`. Document views are built by `sl-app` from posted documents. Raw printing uses the Windows spooler `RAW` data type for ESC/P and ESC/POS; A4/A5 go through PDF and the OS print path (dialog or silent).

## 5. Screens
Printer profiles · Document → printer mapping · Template list / editor / preview · Print log.

## 6. Data
`document_templates` (id, doc_type, printer_kind, name, version, source, is_builtin, is_default)
`print_log` (id, doc_type, doc_id, template_id, template_version, printer_profile_id, user_id, copy_no, is_reprint, printed_at, status OK/FAILED, error)
`document_printer_map` (id, doc_type, user_id, printer_profile_id, copies): one shop-wide row per document type (user_id NULL) and optional per-user overrides.

## 7. Backend commands
`print_document(doc_type, doc_id, profile_id?, copies?)`, `print_preview(doc_type, doc_id, template_id) → pdf/text`, `templates_*`, `printers_list_os`, `printer_test(profile_id)`.

## 8. Acceptance criteria
- F19-AC-001 A 35-line invoice on dot-matrix prints on 2 pages with the "continued" marker, matching the approved sample.
- F19-AC-002 Changing the shop phone in the company profile changes it on all templates.
- F19-AC-003 Printer offline: the invoice is still posted, an error is shown, and reprint works later.
- F19-AC-004 A credit invoice prints 2 copies; a reprint prints 1 marked COPY.

## 9. Implementation status (slice 15)
- Built: migration `0025_documents_print_labels.sql` (versioned `document_templates` with unique (doc_type, printer_kind, name, version) and one default per doc type and printer kind; the shop-wide printer map index; `print_log` lookup index; `label_jobs.requested_start_position`). Built-in templates are seeded for INVOICE, SALES_RETURN, GRN, PURCHASE_RETURN, RECEIPT, SUPPLIER_PAYMENT and BANK_DEPOSIT, by printer kind.
- Services in `sl_app::print`, `sl_app::documents` (document views read from posted records; company header read live on every print and preview, so a phone change shows at once, F19-AC-002) and `sl_app::printers`. Renderers in `sl-infra-print`: the dot-matrix invoice and thermal receipt keep their approved layouts; other documents use the generic text layout (`templates/document.rs`) and A4/A5 as SVG pages (`templates/document_svg.rs`, placeholder for the PDF engine).
- Commands: `print_document`, `print_preview` (document or sample), `print_log_list`, `document_templates_list`, `document_templates_get`, `document_templates_create`, `document_templates_update` (a new version), `printers_list_os` (stub), `printer_test`, `printer_profile_save`, `document_printer_map_set`. The per-document `*_print` commands (invoice, GRN, returns, receipt, supplier payment, bank deposit) are thin wrappers over the same pipeline.
- Copies: a first print of an invoice uses setting `sales` cash/credit copies (1 cash, 2 credit); other documents use the printer map. A reprint prints one copy marked `COPY n`. Copies are limited to 1–10 per print.
- Print log: one row per copy with `OK`. Failed delivery returns `PRINT_FAILED`, rolls back the counted copies and writes a `FAILED` row (marked as a reprint when it was one). Posting is never touched (F19-FR-009/010, F19-AC-003).
- Tests: `sl-app/tests/documents_print.rs` (F19-AC-002/003/004, F19-FR-007/008/009); `sl-infra-print/tests/goldens.rs` (F19-AC-001 35-line invoice on two pages with `continued`, F19-FR-004 header, F19-FR-005 thermal 48 columns, F19-FR-008 COPY marker).
- Deferred: Windows RAW spooler delivery and the OS printer list (spike S2; `printers_list_os` reports unsupported); A4/A5 PDF engine (spike S3; SVG placeholder only); F19-FR-011 cash drawer kick; F19-FR-012 PDF share by email or WhatsApp; the template editor UI and advanced source editing (F19-FR-007 is backend only, versioned); customer statement, quotation, insurance claim, commission and stock count templates; `document_templates` delete (templates are versioned, never removed).

