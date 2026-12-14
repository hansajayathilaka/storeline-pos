-- 0006_items: item catalogue, barcodes, fitments, equivalents and price history
-- (F04).

CREATE TABLE items (
    id                      INTEGER PRIMARY KEY,
    code                    TEXT NOT NULL UNIQUE
                            CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 20),
    part_no                 TEXT,
    description             TEXT NOT NULL CHECK (length(description) <= 80),
    make_id                 INTEGER REFERENCES makes(id),
    category_id             INTEGER REFERENCES categories(id),
    country_id              INTEGER REFERENCES countries(id),
    unit                    TEXT NOT NULL REFERENCES units(code),
    is_stock                INTEGER NOT NULL DEFAULT 1 CHECK (is_stock IN (0, 1)),
    bin_location            TEXT,
    selling_price           INTEGER NOT NULL DEFAULT 0 CHECK (selling_price >= 0),
    min_price               INTEGER,
    last_cost               INTEGER NOT NULL DEFAULT 0,
    last_supplier_price     INTEGER,
    last_supplier_discount_bp INTEGER NOT NULL DEFAULT 0,
    margin_bp               INTEGER NOT NULL DEFAULT 0,
    preferred_supplier_id   INTEGER REFERENCES suppliers(id),
    last_supplier_id        INTEGER REFERENCES suppliers(id),
    reorder_level           INTEGER NOT NULL DEFAULT 0,
    reorder_qty             INTEGER NOT NULL DEFAULT 0,
    tax_code_id             INTEGER,             -- FK: tax_codes (M5)
    notes                   TEXT,
    is_sundry               INTEGER NOT NULL DEFAULT 0 CHECK (is_sundry IN (0, 1)),
    created_at              TEXT NOT NULL,
    created_by              INTEGER NOT NULL REFERENCES users(id),
    updated_at              TEXT,
    updated_by              INTEGER REFERENCES users(id),
    row_version             INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active               INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    CHECK (min_price IS NULL OR min_price <= selling_price)
);

CREATE TABLE item_barcodes (
    id          INTEGER PRIMARY KEY,
    item_id     INTEGER NOT NULL REFERENCES items(id),
    barcode     TEXT NOT NULL UNIQUE,
    kind        TEXT NOT NULL CHECK (kind IN ('EAN13', 'UPC', 'CODE128', 'INTERNAL')),
    is_primary  INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0, 1))
);

CREATE TABLE item_fitments (
    id               INTEGER PRIMARY KEY,
    item_id          INTEGER NOT NULL REFERENCES items(id),
    vehicle_brand_id INTEGER REFERENCES vehicle_brands(id),
    vehicle_model_id INTEGER REFERENCES vehicle_models(id),
    is_universal     INTEGER NOT NULL DEFAULT 0 CHECK (is_universal IN (0, 1)),
    CHECK (is_universal = 1 OR vehicle_brand_id IS NOT NULL)
);

CREATE TABLE item_equivalents (
    item_id_a INTEGER NOT NULL REFERENCES items(id),
    item_id_b INTEGER NOT NULL REFERENCES items(id),
    note      TEXT,
    PRIMARY KEY (item_id_a, item_id_b),
    CHECK (item_id_a < item_id_b)
);

CREATE TABLE item_price_history (
    id          INTEGER PRIMARY KEY,
    item_id     INTEGER NOT NULL REFERENCES items(id),
    changed_at  TEXT NOT NULL,
    changed_by  INTEGER NOT NULL REFERENCES users(id),
    field       TEXT NOT NULL CHECK (field IN ('SELLING_PRICE', 'MIN_PRICE', 'LAST_COST', 'MARGIN')),
    old_value   INTEGER,
    new_value   INTEGER,
    source      TEXT NOT NULL CHECK (source IN ('MANUAL', 'GRN', 'BULK', 'IMPORT', 'COUNT')),
    source_id   INTEGER
);

-- Append-only (F04-FR-007): price history is never updated or deleted.
CREATE TRIGGER item_price_history_no_update BEFORE UPDATE ON item_price_history
BEGIN
    SELECT RAISE(ABORT, 'item_price_history is append-only');
END;

CREATE TRIGGER item_price_history_no_delete BEFORE DELETE ON item_price_history
BEGIN
    SELECT RAISE(ABORT, 'item_price_history is append-only');
END;

-- Built-in "Sundry" non-stock item (F04-FR-011).
INSERT INTO items
    (id, code, description, unit, is_stock, selling_price, last_cost, is_sundry, created_at, created_by)
VALUES
    (1, 'SUNDRY', 'Sundry', 'PCS', 0, 0, 0, 1, '2000-01-01T00:00:00Z', 1);

CREATE INDEX idx_items_category_id ON items(category_id);
CREATE INDEX idx_items_make_id ON items(make_id);
CREATE INDEX idx_items_bin_location ON items(bin_location);
CREATE INDEX idx_items_part_no ON items(part_no);
