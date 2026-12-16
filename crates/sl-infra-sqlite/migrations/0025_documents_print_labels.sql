-- 0025_documents_print_labels: F19 document templates and print-log lookups,
-- one shop-wide printer per document type, and the F14 requested start position.

-- Templates are versioned (F19-FR-007): an edit is a new row with the same
-- doc_type, printer_kind and name and the next version. print_log keeps the
-- template id and version each print used, so old rows stay meaningful.
CREATE UNIQUE INDEX ux_document_templates_version
    ON document_templates (doc_type, printer_kind, name, version);

-- At most one default template per document type and printer kind.
CREATE UNIQUE INDEX ux_document_templates_default
    ON document_templates (doc_type, printer_kind) WHERE is_default = 1;

-- SQLite treats NULLs as distinct in UNIQUE (doc_type, user_id), so the
-- shop-wide default (user_id NULL) needs its own partial unique index.
CREATE UNIQUE INDEX ux_document_printer_map_shop_default
    ON document_printer_map (doc_type) WHERE user_id IS NULL;

CREATE INDEX idx_print_log_doc ON print_log (doc_type, doc_id, id);

-- F14: a start position given when the job is created (default: the sheet state
-- at print time). NULL means "use the sheet state".
ALTER TABLE label_jobs ADD COLUMN requested_start_position INTEGER
    CHECK (requested_start_position IS NULL OR requested_start_position >= 1);

-- Built-in templates (F19-FR-003). `source` holds the editable options: columns,
-- lines_per_page, an optional footer and the show/hide flags. Layout code lives in
-- the renderer; the built-ins are not editable in place, only versioned.
INSERT INTO document_templates (doc_type, printer_kind, name, version, source, is_builtin, is_default, created_at, created_by) VALUES
    ('INVOICE', 'DOT_MATRIX', 'Dot-matrix invoice', 1,
     '{"columns":100,"lines_per_page":30,"show":{"customer_address":true,"cashier":true,"make":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('INVOICE', 'THERMAL', 'Thermal receipt 80 mm', 1,
     '{"columns":48,"show":{"cashier":true,"barcode":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('INVOICE', 'A4', 'A4 invoice', 1,
     '{"columns":100,"lines_per_page":40,"show":{"customer_address":true,"cashier":true,"make":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('INVOICE', 'A5', 'A5 invoice', 1,
     '{"columns":80,"lines_per_page":26,"show":{"customer_address":true,"cashier":true,"make":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('SALES_RETURN', 'DOT_MATRIX', 'Dot-matrix sales return', 1,
     '{"columns":100,"lines_per_page":30}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('SALES_RETURN', 'A4', 'A4 sales return', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('GRN', 'DOT_MATRIX', 'Dot-matrix goods received note', 1,
     '{"columns":100,"lines_per_page":30,"show":{"signature_lines":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('GRN', 'A4', 'A4 goods received note', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('PURCHASE_RETURN', 'DOT_MATRIX', 'Dot-matrix purchase return', 1,
     '{"columns":100,"lines_per_page":30}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('PURCHASE_RETURN', 'A4', 'A4 purchase return', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('RECEIPT', 'DOT_MATRIX', 'Dot-matrix receipt voucher', 1,
     '{"columns":100,"lines_per_page":30}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('RECEIPT', 'THERMAL', 'Thermal receipt voucher 80 mm', 1,
     '{"columns":48}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('RECEIPT', 'A4', 'A4 receipt voucher', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('SUPPLIER_PAYMENT', 'DOT_MATRIX', 'Dot-matrix payment voucher', 1,
     '{"columns":100,"lines_per_page":30,"show":{"signature_lines":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('SUPPLIER_PAYMENT', 'A4', 'A4 payment voucher', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('BANK_DEPOSIT', 'DOT_MATRIX', 'Dot-matrix bank deposit slip', 1,
     '{"columns":100,"lines_per_page":30,"show":{"signature_lines":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('BANK_DEPOSIT', 'A4', 'A4 bank deposit slip', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1);
