-- 0004_refdata: reference lists (F03). Categories, makes, vehicle brands/models and
-- countries are seeded by the fixture pipeline; units and banks are seeded here.

CREATE TABLE categories (
    id                INTEGER PRIMARY KEY,
    name              TEXT NOT NULL UNIQUE,
    name_key          TEXT NOT NULL,
    short_code        TEXT UNIQUE,
    parent_id         INTEGER REFERENCES categories(id),
    default_margin_bp INTEGER,
    created_at        TEXT NOT NULL,
    created_by        INTEGER NOT NULL REFERENCES users(id),
    updated_at        TEXT,
    updated_by        INTEGER REFERENCES users(id),
    row_version       INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active         INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE makes (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    name_key    TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    created_by  INTEGER NOT NULL REFERENCES users(id),
    updated_at  TEXT,
    updated_by  INTEGER REFERENCES users(id),
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE vehicle_brands (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    name_key    TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    created_by  INTEGER NOT NULL REFERENCES users(id),
    updated_at  TEXT,
    updated_by  INTEGER REFERENCES users(id),
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE vehicle_models (
    id           INTEGER PRIMARY KEY,
    brand_id     INTEGER NOT NULL REFERENCES vehicle_brands(id),
    name         TEXT NOT NULL,
    name_key     TEXT NOT NULL,
    short_code   TEXT,
    vehicle_type TEXT NOT NULL CHECK (vehicle_type IN ('M', 'T')),
    created_at   TEXT NOT NULL,
    created_by   INTEGER NOT NULL REFERENCES users(id),
    updated_at   TEXT,
    updated_by   INTEGER REFERENCES users(id),
    row_version  INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active    INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    UNIQUE (brand_id, name)
);

CREATE TABLE countries (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    created_at  TEXT NOT NULL,
    created_by  INTEGER NOT NULL REFERENCES users(id),
    updated_at  TEXT,
    updated_by  INTEGER REFERENCES users(id),
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE units (
    code           TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    allows_decimal INTEGER NOT NULL CHECK (allows_decimal IN (0, 1)),
    is_active      INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

INSERT INTO units (code, name, allows_decimal) VALUES
    ('PCS',  'Pieces',   0),
    ('SET',  'Set',      0),
    ('PAIR', 'Pair',     0),
    ('L',    'Litre',    1),
    ('M',    'Metre',    1),
    ('KG',   'Kilogram', 1),
    ('HR',   'Hour',     1);

CREATE TABLE banks (
    id          INTEGER PRIMARY KEY,
    code        TEXT NOT NULL UNIQUE,
    name        TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    created_by  INTEGER NOT NULL REFERENCES users(id),
    updated_at  TEXT,
    updated_by  INTEGER REFERENCES users(id),
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

-- Licensed commercial banks (Sri Lanka). The fixture seed merges by code.
INSERT INTO banks (code, name, created_at, created_by) VALUES
    ('BOC',      'Bank of Ceylon',                '2000-01-01T00:00:00Z', 1),
    ('PEOPLES',  'People''s Bank',                '2000-01-01T00:00:00Z', 1),
    ('COMBANK',  'Commercial Bank of Ceylon',     '2000-01-01T00:00:00Z', 1),
    ('HNB',      'Hatton National Bank',          '2000-01-01T00:00:00Z', 1),
    ('SAMPATH',  'Sampath Bank',                  '2000-01-01T00:00:00Z', 1),
    ('SEYLAN',   'Seylan Bank',                   '2000-01-01T00:00:00Z', 1),
    ('NTB',      'Nations Trust Bank',            '2000-01-01T00:00:00Z', 1),
    ('DFCC',     'DFCC Bank',                     '2000-01-01T00:00:00Z', 1),
    ('NDB',      'National Development Bank',     '2000-01-01T00:00:00Z', 1),
    ('CARGILLS', 'Cargills Bank',                 '2000-01-01T00:00:00Z', 1),
    ('PANASIA',  'Pan Asia Bank',                 '2000-01-01T00:00:00Z', 1),
    ('UNION',    'Union Bank of Colombo',         '2000-01-01T00:00:00Z', 1),
    ('AMANA',    'Amana Bank',                    '2000-01-01T00:00:00Z', 1),
    ('SCB',      'Standard Chartered Bank',       '2000-01-01T00:00:00Z', 1),
    ('HSBC',     'HSBC',                          '2000-01-01T00:00:00Z', 1),
    ('SBI',      'State Bank of India',           '2000-01-01T00:00:00Z', 1),
    ('INDIAN',   'Indian Bank',                   '2000-01-01T00:00:00Z', 1),
    ('IOB',      'Indian Overseas Bank',          '2000-01-01T00:00:00Z', 1),
    ('MCB',      'MCB Bank',                      '2000-01-01T00:00:00Z', 1),
    ('HABIB',    'Habib Bank',                    '2000-01-01T00:00:00Z', 1);
