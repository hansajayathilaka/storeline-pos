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

All are on Settings › Printers and templates. Changing a profile or the map needs `settings.*`.

| Key | Action |
|---|---|
| `Alt+P` | New printer |
| `Alt+D` | Choose the printer and the copies for a document type |
| `Alt+N` / `F4` | New template / edit template |
| `Enter` | Preview the selected template |
| `F5` | Refresh |

Each printer has an Edit and a "Test page" button. A profile holds the name, kind, Windows printer name (typed), columns, lines per page, condensed print, paper cut, cash drawer and active. The map covers invoice, receipt, sales return, quotation, insurance bill, GRN, purchase return, supplier payment, commission payment, bank deposit, voucher and journal.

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

## 9. Implementation status (slice 15, printing completion)

**Built**

- Migration `0025_documents_print_labels.sql` (versioned `document_templates` with unique (doc_type, printer_kind, name, version) and one default per doc type and printer kind; the shop-wide printer map index; `print_log` lookup index; `label_jobs.requested_start_position`). Built-in templates are seeded for INVOICE, SALES_RETURN, GRN, PURCHASE_RETURN, RECEIPT, SUPPLIER_PAYMENT and BANK_DEPOSIT, by printer kind, A4 and A5 included.
- Services in `sl_app::print`, `sl_app::documents` (document views read from posted records; company header read live on every print and preview, so a phone change shows at once, F19-AC-002) and `sl_app::printers`. Renderers in `sl-infra-print`: the dot-matrix invoice and thermal receipt keep their approved layouts; other documents use the generic text layout (`templates/document.rs`).
- **Delivery (F19-FR-001).** `OutputSink` is the sink the app runs with. The print job carries its printer profile (`SinkDevice`: kind, Windows queue name, drawer flag). A dot-matrix or thermal text stream goes to the Windows spooler as a `RAW` document (`src/spool.rs`, `OpenPrinterW`, `StartDocPrinterW`, `WritePrinter`). Off Windows, and for every other kind, the output is written to the print folder (`.prn`, `.svg`, `.pdf`). A dot-matrix or thermal profile with no Windows queue name fails with `PRINT_FAILED` on Windows.
- **A4 and A5 (F19-FR-006).** A document is one PDF file per copy (`src/pdf.rs` is a small PDF 1.4 writer: Courier and Courier-Bold, WinAnsi text, lines, a valid cross-reference table; `templates/document_pdf.rs` lays out the same pages as the text templates). The preview returns the same PDF, base64 encoded (`print_preview` format `PDF`). A PDF printer profile lays out as A4 and uses the A4 templates. The A4 label sheets (F14) stay SVG.
- **Cash drawer (F19-FR-011).** The drawer pulse `ESC p 0 25 250` comes first on a thermal receipt for a cash sale, on the first print of the document only (a reprint never opens the drawer), and only when the printer profile has the drawer wired (`printer_profiles.drawer_kick`, set in the printer profile). The pulse is part of the receipt bytes, so the RAW send carries it.
- Copies: a first print of an invoice uses setting `sales` cash/credit copies (1 cash, 2 credit); other documents use the printer map. A reprint prints one copy marked `COPY n`. Copies are limited to 1–10 per print.
- Print log: one row per copy with `OK`. Failed delivery returns `PRINT_FAILED`, rolls back the counted copies and writes a `FAILED` row (marked as a reprint when it was one). Posting is never touched (F19-FR-009/010, F19-AC-003). Labels (F14) deliver through the same sink with their printer profile.
- **Template editor (F19-FR-007).** Owner: create a template family (`document_templates_create`) and save a change as a new version (`document_templates_update`, which can also set the default). The options are the template `source`: `columns`, `lines_per_page`, `footer` and `show` flags (customer address, cashier, make, signature lines, page numbers). The backend refuses unknown keys and out-of-range values (`validate_source`). The screen's advanced mode edits the same options as JSON; HTML template source is not built (see deferred).
- **Screens.** Printers and templates screen: profiles, document map, the template list (F4 edit, Alt+N new, Enter preview), the template editor dialog, the print log panel (newest 50 rows; FAILED rows in red with the safe message), and the preview (text for dot-matrix and thermal, a PDF viewer for A4 and A5).
- Tests: `sl-app/tests/documents_print.rs` (F19-AC-002/003/004, F19-FR-007/008/009, F19-FR-011 drawer once and never on reprint, F19-FR-006 PDF to the chosen printer, printer test on its profile); `sl-infra-print/tests/goldens.rs` (F19-AC-001, F19-FR-004/005/008 goldens unchanged); `sl-infra-print/tests/pdf.rs` (valid A4 and A5 PDFs, page count, base64 preview, drawer bytes); unit tests in `pdf.rs`, `sink.rs` (RAW falls back to the print folder off Windows; PDF files), `spool.rs` (Windows only), `thermal_receipt.rs` (drawer bytes); UI: `printers.template.test.ts`, `BridgePrinting.test.ts` (template save, print log, PDF preview).
- Live check (temporary data folder, `sl-server`): owner setup, printer profiles, `printer_test` on A4 (PDF), PDF profile (PDF), thermal and dot-matrix (`.prn`), A5 template version 1 and 2 with the footer shown on the second version, validation refusals (`columns 42` on A4, unknown key `html`), `PRINT_FAILED` with an unwritable print folder. The PDFs open with `pdfinfo` and `pdftotext`.

**Deferred (not built, with the reason)**

- Sending a PDF (A4/A5) to a printer through the operating system. The PDF is saved to the print folder; a silent `printto` path needs a PDF viewer on the shop PC and is not verified. Printing from the viewer works.
- Printer discovery (`printers_list_os`). The list is still empty and the screen says to type the Windows printer name in the profile. EnumPrinters is a follow-up.
- A full PDF engine with embedded fonts. The writer uses the base-14 Courier fonts: Latin-1 text prints, characters outside WinAnsi (Sinhala, Tamil) print as `?`. Logos are not printed on PDF yet.
- HTML template source for A4, A5 and thermal (the advanced mode edits the JSON options only).
- Template delete (templates are versioned, never removed).
- F19-FR-012 PDF share by email or WhatsApp (W).
- Customer statement, quotation, insurance claim, commission and stock count templates (the generic text and PDF layout will serve them once their document views exist).
- Windows verification of the spooler: compiled and clippy-checked for `x86_64-pc-windows-gnu`, not yet run against a real dot-matrix or thermal printer (spike S2 hardware check).
- A "Setting" for the drawer: the switch is the printer profile flag, not a company setting.
- Report PDF export (F18): the backend lays out A4 reports as PDF, but the screens print reports as dot-matrix or thermal text only, so no screen reaches the PDF path yet.
- Visual check of the printers screen at 1366x768 (the layout is built to the screen grid; it has not been viewed in a browser or in the desktop shell).

## 10. Implementation status (slice 20, TAX invoice)

- A sales invoice numbered `TAX-` prints with the TAX INVOICE title, both tax numbers and the tax per code on every layout (dot-matrix, thermal, A4/PDF). The `INVOICE` template family serves it: F19-FR-003's "tax invoice" is a view of the invoice, not a separate template type, so no new `DocType` or seed migration was needed. The layout rules are in [F17 §11](../F17-tax/README.md).
- Tests: `crates/sl-app/tests/tax_invoice_print.rs` (the text of each layout, decoded from the PDF for A4).

