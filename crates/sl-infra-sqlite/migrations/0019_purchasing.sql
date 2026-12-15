-- 0019_purchasing: F13 purchasing core (GRN posting, landed cost, purchase
-- returns), the F12 payables ledger they write to, and their guards.
--
-- - GRN header links: the journal entry of posting, and the reversal (F13-FR-012).
-- - GRN lines carry the extra-cost share of their landed value (F13-FR-006).
-- - Purchase returns (F13-FR-020/021): append-only once posted, as GRNs are.
-- - `ap_entries`: the payables ledger (F12 §6 `ap_open_items`). Every credit
--   (a GRN on credit, an extra cost owed) and every debit (a purchase return, a
--   reversal) is one row; the supplier balance is Σ amount. Rows are never
--   changed or deleted (rule 3). `ap_allocations` links payments to credits; no
--   payment writes it yet (F12 payments are deferred), but a GRN reversal already
--   refuses to run when it has an allocation.
-- - Posting keys: GRN.CASH (cash paid for a cash GRN, or a cash refund on a
--   return). Permissions: stock.receive.post, stock.receive.reverse.

------------------------------------------------------------------------------
-- GRN header and line links.
------------------------------------------------------------------------------

ALTER TABLE grns ADD COLUMN journal_entry_id INTEGER REFERENCES journal_entries(id);
ALTER TABLE grns ADD COLUMN reversal_journal_entry_id INTEGER REFERENCES journal_entries(id);
ALTER TABLE grns ADD COLUMN reversed_at TEXT;
ALTER TABLE grns ADD COLUMN reversed_by INTEGER REFERENCES users(id);
ALTER TABLE grns ADD COLUMN reversal_reason TEXT
    CHECK (reversal_reason IS NULL OR length(reversal_reason) BETWEEN 1 AND 200);

ALTER TABLE grn_lines ADD COLUMN extra_cost_share INTEGER NOT NULL DEFAULT 0
    CHECK (extra_cost_share >= 0);

-- Line numbers are unique within a GRN (idx_grn_lines_grn_line, 0014); the
-- lookups by item and by date are the register and the stock history.
CREATE INDEX idx_grn_lines_item ON grn_lines(item_id);
CREATE INDEX idx_grns_business_date ON grns(business_date, id);
CREATE INDEX idx_grns_supplier_date ON grns(supplier_id, business_date);

-- A line's rates are inside their ranges (F13-BR-001, F13-FR-004).
CREATE TRIGGER grn_lines_shape_insert BEFORE INSERT ON grn_lines
WHEN NEW.qty <= 0
  OR NEW.supplier_price < 0
  OR NEW.discount_bp < 0 OR NEW.discount_bp > 10000
  OR NEW.margin_bp < 0
  OR NEW.unit_cost < 0
  OR NEW.landed_unit_cost < 0
  OR NEW.selling_price < 0
  OR NEW.value < 0
  OR NEW.label_qty < 0
BEGIN
    SELECT RAISE(ABORT, 'grn_lines: a line value is out of range');
END;

-- An extra cost is positive; one paid to "OTHER" names the account it credits.
CREATE TRIGGER grn_extra_costs_shape_insert BEFORE INSERT ON grn_extra_costs
WHEN NEW.amount <= 0
  OR (NEW.payable_to = 'OTHER' AND NEW.gl_account_id IS NULL)
  OR (NEW.payable_to = 'CASH' AND NEW.payee_supplier_id IS NOT NULL)
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs: an extra cost needs a positive amount and a payee that matches its type');
END;

------------------------------------------------------------------------------
-- Purchase returns (F13-FR-020/021). Drafts may change; posted returns are final.
------------------------------------------------------------------------------

CREATE TABLE purchase_returns (
    id                INTEGER PRIMARY KEY,
    number            TEXT UNIQUE,
    status            TEXT NOT NULL CHECK (status IN ('DRAFT', 'POSTED')),
    business_date     TEXT NOT NULL
                      CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    supplier_id       INTEGER NOT NULL REFERENCES suppliers(id),
    supplier_name     TEXT NOT NULL,
    original_grn_id   INTEGER REFERENCES grns(id),
    reason            TEXT NOT NULL DEFAULT '' CHECK (length(reason) <= 200),
    refund_type       TEXT NOT NULL DEFAULT 'PAYABLE' CHECK (refund_type IN ('PAYABLE', 'CASH')),
    total             INTEGER NOT NULL DEFAULT 0 CHECK (total >= 0),
    journal_entry_id  INTEGER UNIQUE REFERENCES journal_entries(id),
    notes             TEXT CHECK (notes IS NULL OR length(notes) <= 500),
    printed_count     INTEGER NOT NULL DEFAULT 0 CHECK (printed_count >= 0),
    client_request_id TEXT UNIQUE,
    created_at        TEXT NOT NULL,
    created_by        INTEGER NOT NULL REFERENCES users(id),
    updated_at        TEXT NOT NULL,
    updated_by        INTEGER NOT NULL REFERENCES users(id),
    posted_at         TEXT,
    posted_by         INTEGER REFERENCES users(id),
    row_version       INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    CHECK ((status = 'POSTED') = (number IS NOT NULL AND posted_at IS NOT NULL
                                  AND posted_by IS NOT NULL AND journal_entry_id IS NOT NULL)),
    CHECK (status <> 'POSTED' OR length(trim(reason)) > 0)
);

-- Posted returns are final; a mistake is corrected by a new return, never edited.
--: only printed_count may increase after posting.
CREATE TRIGGER purchase_returns_final_no_update BEFORE UPDATE ON purchase_returns
WHEN OLD.status = 'POSTED' AND (
       NEW.printed_count < OLD.printed_count
    OR NEW.id IS NOT OLD.id
    OR NEW.number IS NOT OLD.number
    OR NEW.status IS NOT OLD.status
    OR NEW.business_date IS NOT OLD.business_date
    OR NEW.supplier_id IS NOT OLD.supplier_id
    OR NEW.supplier_name IS NOT OLD.supplier_name
    OR NEW.original_grn_id IS NOT OLD.original_grn_id
    OR NEW.reason IS NOT OLD.reason
    OR NEW.refund_type IS NOT OLD.refund_type
    OR NEW.total IS NOT OLD.total
    OR NEW.journal_entry_id IS NOT OLD.journal_entry_id
    OR NEW.notes IS NOT OLD.notes
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.posted_by IS NOT OLD.posted_by
    OR NEW.created_at IS NOT OLD.created_at
    OR NEW.created_by IS NOT OLD.created_by)
BEGIN
    SELECT RAISE(ABORT, 'purchase_returns: a posted return cannot change');
END;

CREATE TRIGGER purchase_returns_insert_guard BEFORE INSERT ON purchase_returns
WHEN NEW.status <> 'DRAFT' OR NEW.printed_count <> 0
BEGIN
    SELECT RAISE(ABORT, 'purchase_returns: insert as DRAFT only');
END;

CREATE TRIGGER purchase_returns_draft_update BEFORE UPDATE ON purchase_returns
WHEN OLD.status = 'DRAFT' AND (
       NEW.id IS NOT OLD.id
    OR NEW.status NOT IN ('DRAFT', 'POSTED')
    OR NEW.printed_count < OLD.printed_count
    OR (NEW.status = 'POSTED'
        AND (NEW.number IS NULL OR NEW.posted_at IS NULL OR NEW.posted_by IS NULL
             OR NEW.journal_entry_id IS NULL)))
BEGIN
    SELECT RAISE(ABORT, 'purchase_returns: a DRAFT may only be edited or posted with its number, journal and posting');
END;

CREATE TRIGGER purchase_returns_no_delete BEFORE DELETE ON purchase_returns
WHEN OLD.status <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'purchase_returns: only a DRAFT return may be deleted');
END;

CREATE TABLE purchase_return_lines (
    id                INTEGER PRIMARY KEY,
    return_id         INTEGER NOT NULL REFERENCES purchase_returns(id),
    line_no           INTEGER NOT NULL CHECK (line_no >= 1),
    grn_line_id       INTEGER REFERENCES grn_lines(id),
    item_id           INTEGER NOT NULL REFERENCES items(id),
    qty               INTEGER NOT NULL CHECK (qty > 0),
    unit_cost         INTEGER NOT NULL CHECK (unit_cost >= 0),
    value             INTEGER NOT NULL CHECK (value >= 0),
    stock_movement_id INTEGER REFERENCES stock_movements(id),
    UNIQUE (return_id, line_no)
);

-- Returned quantities per GRN line (F13-AC-005).
CREATE INDEX idx_purchase_return_lines_grn_line ON purchase_return_lines(grn_line_id);
CREATE INDEX idx_purchase_return_lines_return ON purchase_return_lines(return_id);
CREATE INDEX idx_purchase_returns_supplier_date ON purchase_returns(supplier_id, business_date);

CREATE TRIGGER purchase_return_lines_insert_guard BEFORE INSERT ON purchase_return_lines
WHEN (SELECT status FROM purchase_returns WHERE id = NEW.return_id) <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'purchase_return_lines: lines may only be added to a DRAFT return');
END;

CREATE TRIGGER purchase_return_lines_update_guard BEFORE UPDATE ON purchase_return_lines
WHEN (SELECT status FROM purchase_returns WHERE id = OLD.return_id) <> 'DRAFT'
  OR (SELECT status FROM purchase_returns WHERE id = NEW.return_id) <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'purchase_return_lines: lines of a posted return are immutable');
END;

CREATE TRIGGER purchase_return_lines_delete_guard BEFORE DELETE ON purchase_return_lines
WHEN (SELECT status FROM purchase_returns WHERE id = OLD.return_id) <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'purchase_return_lines: lines of a posted return are immutable');
END;

------------------------------------------------------------------------------
-- Payables ledger (F12 §6, append-only).
------------------------------------------------------------------------------

CREATE TABLE ap_entries (
    id                  INTEGER PRIMARY KEY,
    supplier_id         INTEGER NOT NULL REFERENCES suppliers(id),
    business_date       TEXT NOT NULL
                        CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    doc_type            TEXT NOT NULL
                        CHECK (doc_type IN ('GRN', 'GRN_EXTRA_COST', 'GRN_REVERSAL', 'PURCHASE_RETURN')),
    doc_id              INTEGER NOT NULL,
    doc_no              TEXT NOT NULL,
    supplier_invoice_no TEXT,
    -- + owed to the supplier (credit), − owed by the supplier (debit).
    amount              INTEGER NOT NULL CHECK (amount <> 0),
    created_at          TEXT NOT NULL,
    created_by          INTEGER NOT NULL REFERENCES users(id)
);

-- A credit document adds a positive amount; a debit document a negative one.
CREATE TRIGGER ap_entries_sign_by_type BEFORE INSERT ON ap_entries
WHEN (NEW.doc_type IN ('GRN', 'GRN_EXTRA_COST') AND NEW.amount <= 0)
  OR (NEW.doc_type IN ('GRN_REVERSAL', 'PURCHASE_RETURN') AND NEW.amount >= 0)
BEGIN
    SELECT RAISE(ABORT, 'ap_entries: the amount sign does not match the document type');
END;

CREATE TRIGGER ap_entries_no_update BEFORE UPDATE ON ap_entries
BEGIN
    SELECT RAISE(ABORT, 'ap_entries is append-only');
END;

CREATE TRIGGER ap_entries_no_delete BEFORE DELETE ON ap_entries
BEGIN
    SELECT RAISE(ABORT, 'ap_entries is append-only');
END;

CREATE INDEX idx_ap_entries_supplier ON ap_entries(supplier_id, id);
CREATE INDEX idx_ap_entries_doc ON ap_entries(doc_type, doc_id);

CREATE TABLE ap_allocations (
    id           INTEGER PRIMARY KEY,
    entry_id     INTEGER NOT NULL REFERENCES ap_entries(id),
    amount       INTEGER NOT NULL CHECK (amount > 0),
    allocated_at TEXT NOT NULL,
    allocated_by INTEGER NOT NULL REFERENCES users(id)
);

CREATE TRIGGER ap_allocations_no_update BEFORE UPDATE ON ap_allocations
BEGIN
    SELECT RAISE(ABORT, 'ap_allocations is append-only');
END;

CREATE TRIGGER ap_allocations_no_delete BEFORE DELETE ON ap_allocations
BEGIN
    SELECT RAISE(ABORT, 'ap_allocations is append-only');
END;

CREATE INDEX idx_ap_allocations_entry ON ap_allocations(entry_id);

------------------------------------------------------------------------------
-- Posting keys and permissions.
------------------------------------------------------------------------------

-- Cash paid on a cash GRN, or refunded by a supplier on a cash return: the cash
-- in hand account (1000) by default.
INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
SELECT 'GRN.CASH', NULL, a.id, '2000-01-01T00:00:00Z', 1
FROM gl_accounts a
WHERE a.code = '1000';

-- stock.receive.post (post a GRN or a purchase return): Owner, Manager.
-- stock.receive.reverse (reverse a posted GRN): Owner, Manager.
INSERT INTO role_permissions (role_id, permission) VALUES
    (2, 'stock.receive.post'), (3, 'stock.receive.post'),
    (2, 'stock.receive.reverse'), (3, 'stock.receive.reverse');
