-- 0029_report_presets: F18-FR-005 saved report views per user ("My daily sales").
--
-- A preset is a filter set, not a business document: it is never posted and is not
-- part of the audit-protected history, so its owner may replace it or add another.
-- Presets are private to their user; the service never lists another user's rows.

CREATE TABLE report_presets (
    id           INTEGER PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES users(id),
    report_id    TEXT NOT NULL CHECK (report_id IN (
                     'daily_sales_summary', 'invoice_register',
                     'stock_valuation', 'receivables_ageing')),
    name         TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 60),
    filters_json TEXT NOT NULL CHECK (json_valid(filters_json)),
    created_at   TEXT NOT NULL,
    UNIQUE (user_id, report_id, name)
);

CREATE INDEX report_presets_user ON report_presets (user_id, report_id);
