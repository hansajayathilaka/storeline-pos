-- 0002_company_settings_printing: shop identity, settings overrides, numbering,
-- printer profiles and print history (F02, F19).

CREATE TABLE company_profile (
    id          INTEGER PRIMARY KEY CHECK (id = 1),
    name        TEXT NOT NULL,
    proprietor  TEXT,
    address1    TEXT,
    address2    TEXT,
    address3    TEXT,
    phone1      TEXT,
    phone2      TEXT,
    email       TEXT,
    br_no       TEXT,
    tax_reg_no  TEXT,
    tagline     TEXT,
    footer      TEXT,
    logo        BLOB,
    updated_at  TEXT,
    updated_by  INTEGER REFERENCES users(id),
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1)
);

-- settings holds overrides only; defaults live in the code catalogue (D-4).
CREATE TABLE settings (
    key         TEXT PRIMARY KEY,
    value_json  TEXT NOT NULL,
    updated_at  TEXT,
    updated_by  INTEGER REFERENCES users(id)
);

CREATE TABLE number_series (
    code            TEXT PRIMARY KEY,
    prefix          TEXT NOT NULL,
    next_number     INTEGER NOT NULL CHECK (next_number >= 1),
    padding         INTEGER NOT NULL CHECK (padding >= 1),
    reset_policy    TEXT NOT NULL CHECK (reset_policy IN ('NEVER', 'YEARLY')),
    last_reset_year INTEGER,
    row_version     INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1)
);

-- Defaults from data-conventions §3.
INSERT INTO number_series (code, prefix, next_number, padding, reset_policy) VALUES
    ('INV', 'INV-', 1, 6, 'NEVER'),   -- Invoice
    ('SR',  'SR-',  1, 6, 'NEVER'),   -- Sales return
    ('QT',  'QT-',  1, 6, 'NEVER'),   -- Quotation
    ('PF',  'PF-',  1, 6, 'NEVER'),   -- Proforma
    ('INS', 'INS-', 1, 6, 'NEVER'),   -- Insurance bill
    ('GRN', 'GRN-', 1, 6, 'NEVER'),   -- Goods receiving
    ('PR',  'PR-',  1, 6, 'NEVER'),   -- Purchase return
    ('RC',  'RC-',  1, 6, 'NEVER'),   -- Receipt
    ('SP',  'SP-',  1, 6, 'NEVER'),   -- Supplier payment
    ('CN',  'CN-',  1, 6, 'NEVER'),   -- Customer credit note
    ('DN',  'DN-',  1, 6, 'NEVER'),   -- Customer debit note
    ('SCN', 'SCN-', 1, 6, 'NEVER'),   -- Supplier credit note
    ('SDN', 'SDN-', 1, 6, 'NEVER'),   -- Supplier debit note
    ('ADJ', 'ADJ-', 1, 6, 'NEVER'),   -- Stock adjustment
    ('CNT', 'CNT-', 1, 6, 'NEVER'),   -- Stock count
    ('PV',  'PV-',  1, 6, 'NEVER'),   -- Payment voucher
    ('RV',  'RV-',  1, 6, 'NEVER'),   -- Receipt voucher
    ('JV',  'JV-',  1, 6, 'NEVER'),   -- Journal
    ('CP',  'CP-',  1, 6, 'NEVER'),   -- Commission payment
    ('DEP', 'DEP-', 1, 6, 'NEVER'),   -- Bank deposit
    ('TAX', 'TAX-', 1, 6, 'NEVER');   -- Tax invoice

CREATE TABLE printer_profiles (
    id              INTEGER PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE,
    kind            TEXT NOT NULL CHECK (kind IN ('DOT_MATRIX', 'THERMAL', 'A4', 'A5', 'PDF')),
    os_printer_name TEXT,
    columns         INTEGER CHECK (columns IN (42, 48, 80, 100, 136)),
    lines_per_page  INTEGER,
    condensed       INTEGER NOT NULL DEFAULT 0 CHECK (condensed IN (0, 1)),
    cut_paper       INTEGER NOT NULL DEFAULT 0 CHECK (cut_paper IN (0, 1)),
    drawer_kick     INTEGER NOT NULL DEFAULT 0 CHECK (drawer_kick IN (0, 1)),
    options_json    TEXT,
    created_at      TEXT NOT NULL,
    created_by      INTEGER NOT NULL REFERENCES users(id),
    updated_at      TEXT,
    updated_by      INTEGER REFERENCES users(id),
    row_version     INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active       INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE document_printer_map (
    id                INTEGER PRIMARY KEY,
    doc_type          TEXT NOT NULL,
    user_id           INTEGER REFERENCES users(id),
    printer_profile_id INTEGER NOT NULL REFERENCES printer_profiles(id),
    copies            INTEGER NOT NULL DEFAULT 1 CHECK (copies >= 1),
    UNIQUE (doc_type, user_id)
);

CREATE TABLE document_templates (
    id            INTEGER PRIMARY KEY,
    doc_type      TEXT NOT NULL,
    printer_kind  TEXT NOT NULL,
    name          TEXT NOT NULL,
    version       INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    source        TEXT NOT NULL,
    is_builtin    INTEGER NOT NULL DEFAULT 0 CHECK (is_builtin IN (0, 1)),
    is_default    INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    created_at    TEXT NOT NULL,
    created_by    INTEGER NOT NULL REFERENCES users(id)
);

CREATE TABLE print_log (
    id                 INTEGER PRIMARY KEY,
    doc_type           TEXT NOT NULL,
    doc_id             INTEGER,
    template_id        INTEGER REFERENCES document_templates(id),
    template_version   INTEGER,
    printer_profile_id INTEGER REFERENCES printer_profiles(id),
    user_id            INTEGER REFERENCES users(id),
    copy_no            INTEGER NOT NULL DEFAULT 1,
    is_reprint         INTEGER NOT NULL DEFAULT 0 CHECK (is_reprint IN (0, 1)),
    printed_at         TEXT NOT NULL,
    status             TEXT NOT NULL CHECK (status IN ('OK', 'FAILED')),
    error              TEXT
);
