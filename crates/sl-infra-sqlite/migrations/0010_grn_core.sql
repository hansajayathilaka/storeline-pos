-- 0010_grn_core: goods receiving notes, lines, extra costs and drafts (F13).

CREATE TABLE grns (
    id                    INTEGER PRIMARY KEY,
    number                TEXT UNIQUE,
    business_date         TEXT NOT NULL
                          CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    supplier_id           INTEGER NOT NULL REFERENCES suppliers(id),
    supplier_name         TEXT NOT NULL,
    supplier_invoice_no   TEXT NOT NULL,
    supplier_invoice_date TEXT
                          CHECK (supplier_invoice_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    supplier_invoice_total INTEGER,
    payment_type          TEXT NOT NULL CHECK (payment_type IN ('CREDIT', 'CASH')),
    gross                 INTEGER NOT NULL DEFAULT 0,
    discount_total        INTEGER NOT NULL DEFAULT 0,
    net_total             INTEGER NOT NULL DEFAULT 0,
    extra_cost_total      INTEGER NOT NULL DEFAULT 0,
    tax_total             INTEGER NOT NULL DEFAULT 0,
    grand_total           INTEGER NOT NULL DEFAULT 0,
    status                TEXT NOT NULL CHECK (status IN ('DRAFT', 'POSTED', 'REVERSED')),
    notes                 TEXT,
    posted_at             TEXT,
    posted_by             INTEGER REFERENCES users(id),
    printed_count         INTEGER NOT NULL DEFAULT 0,
    client_request_id     TEXT UNIQUE,
    created_at            TEXT NOT NULL,
    created_by            INTEGER NOT NULL REFERENCES users(id)
);

CREATE TABLE grn_lines (
    id                     INTEGER PRIMARY KEY,
    grn_id                 INTEGER NOT NULL REFERENCES grns(id),
    line_no                INTEGER NOT NULL,
    item_id                INTEGER NOT NULL REFERENCES items(id),
    qty                    INTEGER NOT NULL CHECK (qty > 0),
    supplier_price         INTEGER NOT NULL,
    discount_bp            INTEGER NOT NULL DEFAULT 0,
    unit_cost              INTEGER NOT NULL,
    landed_unit_cost       INTEGER NOT NULL,
    margin_bp              INTEGER NOT NULL DEFAULT 0,
    selling_price          INTEGER NOT NULL,
    update_price           INTEGER NOT NULL DEFAULT 0 CHECK (update_price IN (0, 1)),
    previous_selling_price INTEGER,
    value                  INTEGER NOT NULL,
    label_qty              INTEGER NOT NULL DEFAULT 0,
    tax_code_id            INTEGER,          -- FK: tax_codes (M5)
    stock_movement_id      INTEGER REFERENCES stock_movements(id)
);

CREATE TABLE grn_extra_costs (
    id                INTEGER PRIMARY KEY,
    grn_id            INTEGER NOT NULL REFERENCES grns(id),
    description       TEXT NOT NULL,
    amount            INTEGER NOT NULL,
    payable_to        TEXT NOT NULL CHECK (payable_to IN ('SUPPLIER', 'OTHER', 'CASH')),
    payee_supplier_id INTEGER REFERENCES suppliers(id),
    gl_account_id     INTEGER                -- FK: gl_accounts (M3)
);

CREATE TABLE grn_drafts (
    id           TEXT PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES users(id),
    kind         TEXT NOT NULL CHECK (kind IN ('GRN')),
    payload_json TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

-- The duplicate supplier-invoice warning lookup (F13-AC-006).
CREATE INDEX idx_grns_supplier_invoice ON grns(supplier_id, supplier_invoice_no);

-- Lines and extra costs are append-only (rule 3).
CREATE TRIGGER grn_lines_no_update BEFORE UPDATE ON grn_lines
BEGIN
    SELECT RAISE(ABORT, 'grn_lines is append-only');
END;

CREATE TRIGGER grn_lines_no_delete BEFORE DELETE ON grn_lines
BEGIN
    SELECT RAISE(ABORT, 'grn_lines is append-only');
END;

CREATE TRIGGER grn_extra_costs_no_update BEFORE UPDATE ON grn_extra_costs
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs is append-only');
END;

CREATE TRIGGER grn_extra_costs_no_delete BEFORE DELETE ON grn_extra_costs
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs is append-only');
END;
