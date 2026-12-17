-- 0040_voucher_print_templates: F19 built-in templates for GL vouchers and
-- journal entries (gl_voucher_print, gl_journal_print). The GL tables already
-- exist and doc_type in print tables is plain TEXT, so only seed rows are added.
-- Same shape as the 0025 seeds: versioned, built-in, not editable in place.

INSERT INTO document_templates (doc_type, printer_kind, name, version, source, is_builtin, is_default, created_at, created_by) VALUES
    ('GL_VOUCHER', 'DOT_MATRIX', 'Dot-matrix voucher', 1,
     '{"columns":100,"lines_per_page":30,"show":{"signature_lines":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('GL_VOUCHER', 'A4', 'A4 voucher', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('GL_JOURNAL', 'DOT_MATRIX', 'Dot-matrix journal entry', 1,
     '{"columns":100,"lines_per_page":30,"show":{"signature_lines":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1),
    ('GL_JOURNAL', 'A4', 'A4 journal entry', 1,
     '{"columns":100,"lines_per_page":40,"show":{"signature_lines":true,"page_numbers":true}}',
     1, 1, '2000-01-01T00:00:00Z', 1);
