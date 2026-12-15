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
`print_log` (id, doc_type, doc_id, template_id, printer_profile_id, user_id, copy_no, printed_at, status)

## 7. Backend commands
`print_document(doc_type, doc_id, profile_id?, copies?)`, `print_preview(doc_type, doc_id, template_id) → pdf/text`, `templates_*`, `printers_list_os`, `printer_test(profile_id)`.

## 8. Acceptance criteria
- F19-AC-001 A 35-line invoice on dot-matrix prints on 2 pages with the "continued" marker, matching the approved sample.
- F19-AC-002 Changing the shop phone in the company profile changes it on all templates.
- F19-AC-003 Printer offline: the invoice is still posted, an error is shown, and reprint works later.
- F19-AC-004 A credit invoice prints 2 copies; a reprint prints 1 marked COPY.
