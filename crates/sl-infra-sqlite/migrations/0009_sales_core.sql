-- 0009_sales_core: counter-sale invoices, lines, tenders and drafts (F06).

CREATE TABLE sales_invoices (
    id                    INTEGER PRIMARY KEY,
    number                TEXT UNIQUE,
    business_date         TEXT NOT NULL
                          CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    status                TEXT NOT NULL CHECK (status IN ('DRAFT', 'POSTED', 'VOID')),
    customer_id           INTEGER REFERENCES customers(id),
    customer_name         TEXT,
    customer_address      TEXT,
    customer_phone        TEXT,
    salesperson_user_id   INTEGER NOT NULL REFERENCES users(id),
    mechanic_id           INTEGER REFERENCES mechanics(id),
    gross                 INTEGER NOT NULL DEFAULT 0,
    line_discount_total   INTEGER NOT NULL DEFAULT 0,
    invoice_discount      INTEGER NOT NULL DEFAULT 0,
    tax_total             INTEGER NOT NULL DEFAULT 0,
    rounding              INTEGER NOT NULL DEFAULT 0,
    net_total             INTEGER NOT NULL DEFAULT 0,
    paid_total            INTEGER NOT NULL DEFAULT 0,
    on_account            INTEGER NOT NULL DEFAULT 0,
    change_given          INTEGER NOT NULL DEFAULT 0,
    cost_total            INTEGER,
    vehicle_no            TEXT,
    notes                 TEXT,
    posted_at             TEXT,
    posted_by             INTEGER REFERENCES users(id),
    printed_count         INTEGER NOT NULL DEFAULT 0,
    void_reason           TEXT,
    voided_by             INTEGER REFERENCES users(id),
    voided_at             TEXT,
    approval_id           INTEGER REFERENCES approvals(id),
    client_request_id     TEXT UNIQUE,
    created_at            TEXT NOT NULL,
    created_by            INTEGER NOT NULL REFERENCES users(id)
);

CREATE TABLE sales_invoice_lines (
    id                 INTEGER PRIMARY KEY,
    invoice_id         INTEGER NOT NULL REFERENCES sales_invoices(id),
    line_no            INTEGER NOT NULL,
    item_id            INTEGER NOT NULL REFERENCES items(id),
    item_code          TEXT NOT NULL,
    description        TEXT NOT NULL,
    qty                INTEGER NOT NULL,
    unit               TEXT NOT NULL,
    unit_price         INTEGER NOT NULL,
    discount_bp        INTEGER NOT NULL DEFAULT 0,
    discount_amount    INTEGER NOT NULL DEFAULT 0,
    net_unit_price     INTEGER NOT NULL,
    amount             INTEGER NOT NULL,
    tax_code_id        INTEGER,             -- FK: tax_codes (M5)
    tax_amount         INTEGER NOT NULL DEFAULT 0,
    cost_amount        INTEGER,
    stock_movement_id  INTEGER REFERENCES stock_movements(id),
    approval_id        INTEGER REFERENCES approvals(id)
);

CREATE TABLE sales_tenders (
    id          INTEGER PRIMARY KEY,
    invoice_id  INTEGER NOT NULL REFERENCES sales_invoices(id),
    kind        TEXT NOT NULL CHECK (kind IN ('CASH', 'CHEQUE', 'CARD', 'ON_ACCOUNT')),
    amount      INTEGER NOT NULL CHECK (amount > 0),
    cheque_id   INTEGER,                    -- FK: cheques (M3)
    reference   TEXT
);

-- At most one ON_ACCOUNT tender per invoice.
CREATE UNIQUE INDEX idx_sales_tenders_one_on_account ON sales_tenders(invoice_id)
    WHERE kind = 'ON_ACCOUNT';

CREATE TABLE sales_drafts (
    id           TEXT PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES users(id),
    kind         TEXT NOT NULL CHECK (kind IN ('INVOICE')),
    payload_json TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

-- A posted invoice is immutable. It may only be reprinted (printed_count) or
-- voided (status POSTED -> VOID plus void_reason/voided_by/voided_at). A VOID
-- invoice may not change at all.
CREATE TRIGGER sales_invoices_posted_immutable BEFORE UPDATE ON sales_invoices
WHEN OLD.status IN ('POSTED', 'VOID') AND (
    OLD.status = 'VOID'
    OR (NEW.status <> OLD.status AND NOT (OLD.status = 'POSTED' AND NEW.status = 'VOID'))
    OR NEW.number <> OLD.number
    OR NEW.business_date <> OLD.business_date
    OR NEW.customer_id IS NOT OLD.customer_id
    OR NEW.customer_name IS NOT OLD.customer_name
    OR NEW.customer_address IS NOT OLD.customer_address
    OR NEW.customer_phone IS NOT OLD.customer_phone
    OR NEW.salesperson_user_id <> OLD.salesperson_user_id
    OR NEW.mechanic_id IS NOT OLD.mechanic_id
    OR NEW.gross <> OLD.gross
    OR NEW.line_discount_total <> OLD.line_discount_total
    OR NEW.invoice_discount <> OLD.invoice_discount
    OR NEW.tax_total <> OLD.tax_total
    OR NEW.rounding <> OLD.rounding
    OR NEW.net_total <> OLD.net_total
    OR NEW.paid_total <> OLD.paid_total
    OR NEW.on_account <> OLD.on_account
    OR NEW.change_given <> OLD.change_given
    OR NEW.cost_total IS NOT OLD.cost_total
    OR NEW.vehicle_no IS NOT OLD.vehicle_no
    OR NEW.notes IS NOT OLD.notes
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.posted_by IS NOT OLD.posted_by
    OR NEW.approval_id IS NOT OLD.approval_id
    OR NEW.client_request_id IS NOT OLD.client_request_id
    OR NEW.created_at <> OLD.created_at
    OR NEW.created_by <> OLD.created_by
)
BEGIN
    SELECT RAISE(ABORT, 'sales_invoices: posted invoice is immutable');
END;

-- Lines and tenders are append-only (rule 3).
CREATE TRIGGER sales_invoice_lines_no_update BEFORE UPDATE ON sales_invoice_lines
BEGIN
    SELECT RAISE(ABORT, 'sales_invoice_lines is append-only');
END;

CREATE TRIGGER sales_invoice_lines_no_delete BEFORE DELETE ON sales_invoice_lines
BEGIN
    SELECT RAISE(ABORT, 'sales_invoice_lines is append-only');
END;

CREATE TRIGGER sales_tenders_no_update BEFORE UPDATE ON sales_tenders
BEGIN
    SELECT RAISE(ABORT, 'sales_tenders is append-only');
END;

CREATE TRIGGER sales_tenders_no_delete BEFORE DELETE ON sales_tenders
BEGIN
    SELECT RAISE(ABORT, 'sales_tenders is append-only');
END;
