-- 0008_stock_core: stock movements, balances and FIFO cost layers (F05).

CREATE TABLE stock_movements (
    id              INTEGER PRIMARY KEY,
    item_id         INTEGER NOT NULL REFERENCES items(id),
    business_date   TEXT NOT NULL
                    CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    type            TEXT NOT NULL CHECK (type IN
                        ('OPENING', 'GRN', 'PURCHASE_RETURN', 'SALE', 'SALE_RETURN',
                         'COUNT_GAIN', 'COUNT_LOSS', 'ADJUST_IN', 'ADJUST_OUT', 'REVERSAL')),
    qty             INTEGER NOT NULL CHECK (qty <> 0),
    unit_cost       INTEGER NOT NULL,
    total_cost      INTEGER NOT NULL,
    unit_price      INTEGER,
    source_type     TEXT NOT NULL,
    source_id       INTEGER,
    source_line_id  INTEGER,
    party_name      TEXT,
    user_id         INTEGER NOT NULL REFERENCES users(id),
    reversal_of_id  INTEGER REFERENCES stock_movements(id),
    created_at      TEXT NOT NULL
);

-- Append-only (F05-FR-005): movements are never updated or deleted.
CREATE TRIGGER stock_movements_no_update BEFORE UPDATE ON stock_movements
BEGIN
    SELECT RAISE(ABORT, 'stock_movements is append-only');
END;

CREATE TRIGGER stock_movements_no_delete BEFORE DELETE ON stock_movements
BEGIN
    SELECT RAISE(ABORT, 'stock_movements is append-only');
END;

CREATE TABLE stock_balances (
    item_id      INTEGER PRIMARY KEY REFERENCES items(id),
    qty          INTEGER NOT NULL DEFAULT 0,
    value        INTEGER NOT NULL DEFAULT 0,
    last_in_date TEXT,
    last_out_date TEXT
);

CREATE TABLE cost_layers (
    id                  INTEGER PRIMARY KEY,
    item_id             INTEGER NOT NULL REFERENCES items(id),
    business_date       TEXT NOT NULL
                        CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    source_movement_id  INTEGER NOT NULL REFERENCES stock_movements(id),
    unit_cost           INTEGER NOT NULL,
    qty_in              INTEGER NOT NULL CHECK (qty_in > 0),
    qty_remaining       INTEGER NOT NULL CHECK (qty_remaining >= 0 AND qty_remaining <= qty_in)
);

CREATE TABLE cost_layer_consumptions (
    id                   INTEGER PRIMARY KEY,
    movement_id          INTEGER NOT NULL REFERENCES stock_movements(id),
    layer_id             INTEGER REFERENCES cost_layers(id),
    qty                  INTEGER NOT NULL,
    unit_cost            INTEGER NOT NULL,
    unit_cost_e4         INTEGER NOT NULL,     -- cents * 10^4 (FIFO 4 extra decimals)
    is_unfunded          INTEGER NOT NULL DEFAULT 0 CHECK (is_unfunded IN (0, 1)),
    settled_by_layer_id  INTEGER REFERENCES cost_layers(id),
    settled_at           TEXT
);

-- Only the settlement columns may change once a consumption is written.
CREATE TRIGGER cost_layer_consumptions_limited_update BEFORE UPDATE ON cost_layer_consumptions
WHEN (OLD.movement_id <> NEW.movement_id
   OR OLD.layer_id IS NOT NEW.layer_id
   OR OLD.qty <> NEW.qty
   OR OLD.unit_cost <> NEW.unit_cost
   OR OLD.unit_cost_e4 <> NEW.unit_cost_e4
   OR OLD.is_unfunded <> NEW.is_unfunded)
BEGIN
    SELECT RAISE(ABORT, 'cost_layer_consumptions: only settled_by_layer_id/settled_at may change');
END;

CREATE TRIGGER cost_layer_consumptions_no_delete BEFORE DELETE ON cost_layer_consumptions
BEGIN
    SELECT RAISE(ABORT, 'cost_layer_consumptions is append-only');
END;

-- Open layers are looked up by item and FIFO order (date, then id).
CREATE INDEX idx_cost_layers_open ON cost_layers(item_id, business_date, id)
    WHERE qty_remaining > 0;
