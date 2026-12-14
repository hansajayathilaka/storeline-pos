-- 0005_parties: customer groups, customers, suppliers, commission schemes and
-- mechanics (F10, F12, F15).

CREATE TABLE customer_groups (
    id                  INTEGER PRIMARY KEY,
    code                TEXT NOT NULL UNIQUE,
    name                TEXT NOT NULL,
    default_discount_bp INTEGER NOT NULL DEFAULT 0
);

INSERT INTO customer_groups (id, code, name) VALUES
    (1, 'RETAIL',   'Retail'),
    (2, 'MECHANIC', 'Mechanic / Garage'),
    (3, 'TRADE',    'Trade'),
    (4, 'OTHER',    'Other');

CREATE TABLE customers (
    id            INTEGER PRIMARY KEY,
    code          TEXT NOT NULL UNIQUE
                  CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 20),
    name          TEXT NOT NULL,
    address1      TEXT,
    address2      TEXT,
    address3      TEXT,
    city          TEXT,
    contact_person TEXT,
    mobile        TEXT,
    phone         TEXT,
    email         TEXT,
    nic_br_no     TEXT,
    group_id      INTEGER NOT NULL REFERENCES customer_groups(id),
    credit_limit  INTEGER NOT NULL DEFAULT 0,
    credit_days   INTEGER,
    on_hold       INTEGER NOT NULL DEFAULT 0 CHECK (on_hold IN (0, 1)),
    notes         TEXT,
    created_at    TEXT NOT NULL,
    created_by    INTEGER NOT NULL REFERENCES users(id),
    updated_at    TEXT,
    updated_by    INTEGER REFERENCES users(id),
    row_version   INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active     INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE suppliers (
    id            INTEGER PRIMARY KEY,
    code          TEXT NOT NULL UNIQUE
                  CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 20),
    name          TEXT NOT NULL,
    short_name    TEXT NOT NULL DEFAULT '',
    address1      TEXT,
    address2      TEXT,
    address3      TEXT,
    city          TEXT,
    contact_person TEXT,
    mobile        TEXT,
    phone         TEXT,
    email         TEXT,
    terms_days    INTEGER NOT NULL DEFAULT 30,
    bank_name     TEXT,
    bank_account_no TEXT,
    notes         TEXT,
    created_at    TEXT NOT NULL,
    created_by    INTEGER NOT NULL REFERENCES users(id),
    updated_at    TEXT,
    updated_by    INTEGER REFERENCES users(id),
    row_version   INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active     INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

-- Scheme header only (F15 §6), so mechanics.scheme_id has a real FK.
CREATE TABLE commission_schemes (
    id                INTEGER PRIMARY KEY,
    name              TEXT NOT NULL,
    type              TEXT NOT NULL CHECK (type IN ('FLAT', 'CATEGORY', 'FIXED_PER_ITEM', 'TIERED')),
    base              TEXT NOT NULL CHECK (base IN ('SALES', 'GROSS_PROFIT')),
    include_non_stock INTEGER NOT NULL DEFAULT 0 CHECK (include_non_stock IN (0, 1)),
    payable_on        TEXT NOT NULL CHECK (payable_on IN ('POSTING', 'FULL_PAYMENT')),
    default_rate_bp   INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE mechanics (
    id          INTEGER PRIMARY KEY,
    code        TEXT NOT NULL UNIQUE
                CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 20),
    name        TEXT NOT NULL,
    garage_name TEXT,
    area        TEXT,
    mobile      TEXT,
    nic         TEXT,
    scheme_id   INTEGER REFERENCES commission_schemes(id),
    customer_id INTEGER REFERENCES customers(id),
    notes       TEXT,
    created_at  TEXT NOT NULL,
    created_by  INTEGER NOT NULL REFERENCES users(id),
    updated_at  TEXT,
    updated_by  INTEGER REFERENCES users(id),
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);
