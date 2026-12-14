-- 0011_labels: label templates, jobs and sheet state (F14).

CREATE TABLE label_templates (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    kind        TEXT NOT NULL CHECK (kind IN ('DOT_MATRIX', 'A4_SHEET', 'THERMAL')),
    layout_json TEXT NOT NULL,
    version     INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    is_builtin  INTEGER NOT NULL DEFAULT 0 CHECK (is_builtin IN (0, 1)),
    is_default  INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    created_at  TEXT NOT NULL,
    created_by  INTEGER NOT NULL REFERENCES users(id),
    updated_at  TEXT,
    updated_by  INTEGER REFERENCES users(id),
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

-- The three F14-FR-003 built-ins. Layout geometry is refined in slice 5.
INSERT INTO label_templates (name, kind, layout_json, version, is_builtin, is_default, created_at, created_by) VALUES
    ('Dot-matrix tag sheet', 'DOT_MATRIX',
     '{"printer_columns":136,"condensed":true,"tags_across":5,"tag_width":27,"gutter":0,"lines_per_tag":4,"row_pitch_lines":6,"top_margin_lines":0,"positions_per_sheet":55}',
     1, 1, 1, '2000-01-01T00:00:00Z', 1),
    ('A4 label sheet', 'A4_SHEET',
     '{"rows":8,"columns":3,"margins_mm":[15,15,15,15],"label_width_mm":60,"label_height_mm":35,"fields":["code","description","selling_price","barcode"],"barcode":true}',
     1, 1, 0, '2000-01-01T00:00:00Z', 1),
    ('Thermal 80 mm', 'THERMAL',
     '{"width_chars":42,"fields":["code","description","selling_price","barcode"],"barcode":true}',
     1, 1, 0, '2000-01-01T00:00:00Z', 1);

CREATE TABLE label_jobs (
    id                 INTEGER PRIMARY KEY,
    created_at         TEXT NOT NULL,
    user_id            INTEGER NOT NULL REFERENCES users(id),
    template_id        INTEGER NOT NULL REFERENCES label_templates(id),
    source_type        TEXT NOT NULL,
    source_id          INTEGER,
    start_position     INTEGER NOT NULL DEFAULT 1,
    total_labels       INTEGER NOT NULL DEFAULT 0,
    printed_at         TEXT,
    printer_profile_id INTEGER REFERENCES printer_profiles(id),
    status             TEXT NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT', 'PRINTED', 'FAILED'))
);

CREATE TABLE label_job_lines (
    id                 INTEGER PRIMARY KEY,
    job_id             INTEGER NOT NULL REFERENCES label_jobs(id),
    line_no            INTEGER NOT NULL,
    item_id            INTEGER NOT NULL REFERENCES items(id),
    qty                INTEGER NOT NULL,
    printed_values_json TEXT
);

CREATE TABLE label_sheet_state (
    template_id   INTEGER PRIMARY KEY REFERENCES label_templates(id),
    next_position INTEGER NOT NULL DEFAULT 1
);
