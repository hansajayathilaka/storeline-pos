-- 0018_stock_ledger_core: completes the F05 inventory ledger (§7).
--
-- - Exact value per item (`stock_balances.value_e4`, cents × 10⁴) and the cents
--   that an unfunded settlement adds to a movement (`settlement_cost`).
-- - Sign and shape guards: a movement's quantity sign follows its type, and a
--   layer consumption names a layer unless it is unfunded.
-- - `unfunded_settlements`: the append-only record of an inbound settling part of
--   an unfunded issue (F05-FR-010/012). A settlement is recorded here, not by
--   changing the consumption, because the consumption may be settled in parts.
-- - Stock counts (F05-FR-020..026) and stock adjustments (F05-FR-030/031).
-- - The stock posting keys and the stock permissions. (The CNT and ADJ number
--   series are seeded by 0002.)

ALTER TABLE stock_balances ADD COLUMN value_e4 INTEGER NOT NULL DEFAULT 0;
ALTER TABLE stock_movements ADD COLUMN settlement_cost INTEGER NOT NULL DEFAULT 0;

CREATE TRIGGER stock_movements_sign_by_type BEFORE INSERT ON stock_movements
WHEN (NEW.type IN ('OPENING', 'GRN', 'SALE_RETURN', 'COUNT_GAIN', 'ADJUST_IN') AND NEW.qty < 0)
  OR (NEW.type IN ('PURCHASE_RETURN', 'SALE', 'COUNT_LOSS', 'ADJUST_OUT') AND NEW.qty > 0)
BEGIN
    SELECT RAISE(ABORT, 'stock_movements: the quantity sign does not match the movement type');
END;

CREATE TRIGGER cost_layer_consumptions_shape BEFORE INSERT ON cost_layer_consumptions
WHEN NEW.qty <= 0
  OR NEW.unit_cost < 0
  OR NEW.unit_cost_e4 <> NEW.unit_cost * 10000
  OR (NEW.is_unfunded = 1 AND NEW.layer_id IS NOT NULL)
  OR (NEW.is_unfunded = 0 AND NEW.layer_id IS NULL)
BEGIN
    SELECT RAISE(ABORT, 'cost_layer_consumptions: a layer consumption names its layer; an unfunded one names none');
END;

------------------------------------------------------------------------------
-- Unfunded settlements (append-only).
------------------------------------------------------------------------------

CREATE TABLE unfunded_settlements (
    id                    INTEGER PRIMARY KEY,
    consumption_id        INTEGER NOT NULL REFERENCES cost_layer_consumptions(id),
    inbound_movement_id   INTEGER NOT NULL REFERENCES stock_movements(id),
    layer_id              INTEGER NOT NULL REFERENCES cost_layers(id),
    qty                   INTEGER NOT NULL CHECK (qty > 0),
    provisional_unit_cost INTEGER NOT NULL CHECK (provisional_unit_cost >= 0),
    actual_unit_cost      INTEGER NOT NULL CHECK (actual_unit_cost >= 0),
    created_at            TEXT NOT NULL
);

CREATE TRIGGER unfunded_settlements_no_update BEFORE UPDATE ON unfunded_settlements
BEGIN
    SELECT RAISE(ABORT, 'unfunded_settlements is append-only');
END;

CREATE TRIGGER unfunded_settlements_no_delete BEFORE DELETE ON unfunded_settlements
BEGIN
    SELECT RAISE(ABORT, 'unfunded_settlements is append-only');
END;

CREATE INDEX idx_unfunded_settlements_consumption ON unfunded_settlements(consumption_id);
CREATE INDEX idx_unfunded_settlements_movement ON unfunded_settlements(inbound_movement_id);

------------------------------------------------------------------------------
-- Stock counts (F05 §7). The number is allocated when the count is posted, so
-- cancelled counts leave no gap in the CNT series.
------------------------------------------------------------------------------

CREATE TABLE stock_counts (
    id              INTEGER PRIMARY KEY,
    number          TEXT UNIQUE,
    mode            TEXT NOT NULL CHECK (mode IN ('NORMAL', 'OPENING')),
    status          TEXT NOT NULL CHECK (status IN ('DRAFT', 'COUNTING', 'POSTED', 'CANCELLED')),
    business_date   TEXT NOT NULL
                    CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    scope_json      TEXT NOT NULL DEFAULT '{}',
    zero_uncounted  INTEGER NOT NULL DEFAULT 0 CHECK (zero_uncounted IN (0, 1)),
    note            TEXT CHECK (note IS NULL OR length(note) <= 500),
    snapshot_at     TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    created_by      INTEGER NOT NULL REFERENCES users(id),
    posted_at       TEXT,
    posted_by       INTEGER REFERENCES users(id),
    cancelled_at    TEXT,
    cancelled_by    INTEGER REFERENCES users(id),
    row_version     INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    CHECK ((status = 'POSTED') = (posted_at IS NOT NULL AND posted_by IS NOT NULL AND number IS NOT NULL)),
    CHECK ((status = 'CANCELLED') = (cancelled_at IS NOT NULL AND cancelled_by IS NOT NULL))
);

-- A posted or cancelled count is final; a count is cancelled, never deleted.
CREATE TRIGGER stock_counts_final_no_update BEFORE UPDATE ON stock_counts
WHEN OLD.status IN ('POSTED', 'CANCELLED')
BEGIN
    SELECT RAISE(ABORT, 'stock_counts: a posted or cancelled count cannot change');
END;

CREATE TRIGGER stock_counts_no_delete BEFORE DELETE ON stock_counts
BEGIN
    SELECT RAISE(ABORT, 'stock_counts cannot be deleted; cancel the count instead');
END;

CREATE TABLE stock_count_lines (
    id           INTEGER PRIMARY KEY,
    count_id     INTEGER NOT NULL REFERENCES stock_counts(id),
    line_no      INTEGER NOT NULL CHECK (line_no >= 1),
    item_id      INTEGER NOT NULL REFERENCES items(id),
    system_qty   INTEGER NOT NULL,
    counted_qty  INTEGER CHECK (counted_qty IS NULL OR counted_qty >= 0),
    unit_cost    INTEGER CHECK (unit_cost IS NULL OR unit_cost >= 0),
    counted_by   INTEGER REFERENCES users(id),
    counted_at   TEXT,
    note         TEXT CHECK (note IS NULL OR length(note) <= 200),
    approval_id  INTEGER REFERENCES approvals(id),
    UNIQUE (count_id, line_no),
    UNIQUE (count_id, item_id)
);

CREATE INDEX idx_stock_count_lines_item ON stock_count_lines(item_id);

CREATE TRIGGER stock_count_lines_locked_insert BEFORE INSERT ON stock_count_lines
WHEN (SELECT status FROM stock_counts WHERE id = NEW.count_id) IN ('POSTED', 'CANCELLED')
BEGIN
    SELECT RAISE(ABORT, 'stock_count_lines: the count is closed');
END;

CREATE TRIGGER stock_count_lines_locked_update BEFORE UPDATE ON stock_count_lines
WHEN (SELECT status FROM stock_counts WHERE id = OLD.count_id) IN ('POSTED', 'CANCELLED')
BEGIN
    SELECT RAISE(ABORT, 'stock_count_lines: the count is closed');
END;

CREATE TRIGGER stock_count_lines_no_delete BEFORE DELETE ON stock_count_lines
BEGIN
    SELECT RAISE(ABORT, 'stock_count_lines cannot be deleted');
END;

CREATE INDEX idx_stock_counts_status ON stock_counts(status);

------------------------------------------------------------------------------
-- Stock adjustments (F05 §7). Posted adjustments are final.
------------------------------------------------------------------------------

CREATE TABLE stock_adjustments (
    id              INTEGER PRIMARY KEY,
    number          TEXT UNIQUE,
    reason          TEXT NOT NULL CHECK (reason IN
                        ('DAMAGED', 'LOST', 'FOUND', 'WARRANTY_REPLACEMENT', 'OWN_USE', 'OTHER')),
    status          TEXT NOT NULL CHECK (status IN ('DRAFT', 'POSTED')),
    business_date   TEXT NOT NULL
                    CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    note            TEXT CHECK (note IS NULL OR length(note) <= 500),
    created_at      TEXT NOT NULL,
    created_by      INTEGER NOT NULL REFERENCES users(id),
    updated_at      TEXT NOT NULL,
    updated_by      INTEGER NOT NULL REFERENCES users(id),
    posted_at       TEXT,
    posted_by       INTEGER REFERENCES users(id),
    row_version     INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    CHECK ((status = 'POSTED') = (posted_at IS NOT NULL AND posted_by IS NOT NULL AND number IS NOT NULL))
);

CREATE TRIGGER stock_adjustments_final_no_update BEFORE UPDATE ON stock_adjustments
WHEN OLD.status = 'POSTED'
BEGIN
    SELECT RAISE(ABORT, 'stock_adjustments: a posted adjustment cannot change');
END;

CREATE TRIGGER stock_adjustments_no_delete BEFORE DELETE ON stock_adjustments
BEGIN
    SELECT RAISE(ABORT, 'stock_adjustments cannot be deleted');
END;

CREATE TABLE stock_adjustment_lines (
    id                INTEGER PRIMARY KEY,
    adjustment_id     INTEGER NOT NULL REFERENCES stock_adjustments(id),
    line_no           INTEGER NOT NULL CHECK (line_no >= 1),
    item_id           INTEGER NOT NULL REFERENCES items(id),
    qty               INTEGER NOT NULL CHECK (qty <> 0),
    unit_cost         INTEGER CHECK (unit_cost IS NULL OR unit_cost >= 0),
    note              TEXT CHECK (note IS NULL OR length(note) <= 200),
    stock_movement_id INTEGER REFERENCES stock_movements(id),
    UNIQUE (adjustment_id, line_no)
);

CREATE INDEX idx_stock_adjustment_lines_item ON stock_adjustment_lines(item_id);
CREATE INDEX idx_stock_adjustments_status ON stock_adjustments(status);

CREATE TRIGGER stock_adjustment_lines_locked_insert BEFORE INSERT ON stock_adjustment_lines
WHEN (SELECT status FROM stock_adjustments WHERE id = NEW.adjustment_id) = 'POSTED'
BEGIN
    SELECT RAISE(ABORT, 'stock_adjustment_lines: the adjustment is posted');
END;

CREATE TRIGGER stock_adjustment_lines_locked_update BEFORE UPDATE ON stock_adjustment_lines
WHEN (SELECT status FROM stock_adjustments WHERE id = OLD.adjustment_id) = 'POSTED'
  OR OLD.stock_movement_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'stock_adjustment_lines: the adjustment is posted');
END;

CREATE TRIGGER stock_adjustment_lines_locked_delete BEFORE DELETE ON stock_adjustment_lines
WHEN (SELECT status FROM stock_adjustments WHERE id = OLD.adjustment_id) = 'POSTED'
BEGIN
    SELECT RAISE(ABORT, 'stock_adjustment_lines: the adjustment is posted');
END;

------------------------------------------------------------------------------
-- Number series, posting keys and permissions.
------------------------------------------------------------------------------

-- Stock posting keys (F16-FR-002): inventory (1300), cost of sales (5000) and
-- opening balance equity (3900). The count and adjustment gain/loss keys are
-- already mapped (0017).
INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
SELECT m.k, NULL, a.id, '2000-01-01T00:00:00Z', 1
FROM (
    SELECT 'STOCK.INVENTORY' AS k, '1300' AS code
    UNION ALL SELECT 'STOCK.COST', '5000'
    UNION ALL SELECT 'STOCK.OPENING', '3900'
) AS m
JOIN gl_accounts a ON a.code = m.code;

-- stock.view: Owner, Manager, Storekeeper, Accountant. stock.adjust (draft an
-- adjustment): Owner, Manager, Storekeeper. stock.opening.approve (a repeat
-- opening count of an item): Owner only.
INSERT INTO role_permissions (role_id, permission) VALUES
    (2, 'stock.view'), (3, 'stock.view'), (5, 'stock.view'), (6, 'stock.view'),
    (2, 'stock.adjust'), (3, 'stock.adjust'), (5, 'stock.adjust'),
    (2, 'stock.opening.approve');
