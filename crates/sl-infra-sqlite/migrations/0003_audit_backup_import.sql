-- 0003_audit_backup_import: append-only audit log, backup history, import tracking
-- (F21, F20, F22).

CREATE TABLE audit_log (
    id          INTEGER PRIMARY KEY,
    at          TEXT NOT NULL,
    user_id     INTEGER NOT NULL REFERENCES users(id),
    approver_id INTEGER REFERENCES users(id),
    action      TEXT NOT NULL,
    entity_type TEXT,
    entity_id   INTEGER,
    entity_code TEXT,
    summary     TEXT,
    diff_json   TEXT,
    client      TEXT,
    app_version TEXT,
    prev_hash   BLOB,
    hash        BLOB
);

-- Append-only (F21-FR-003): no UPDATE or DELETE, enforced in the database.
CREATE TRIGGER audit_log_no_update BEFORE UPDATE ON audit_log
BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;

CREATE TRIGGER audit_log_no_delete BEFORE DELETE ON audit_log
BEGIN
    SELECT RAISE(ABORT, 'audit_log is append-only');
END;

CREATE TABLE backup_runs (
    id           INTEGER PRIMARY KEY,
    started_at   TEXT NOT NULL,
    finished_at  TEXT,
    kind         TEXT NOT NULL CHECK (kind IN ('AUTO', 'MANUAL', 'PRE_UPGRADE', 'SAFETY')),
    file_path    TEXT,
    size         INTEGER,
    sha256       TEXT,
    targets_json TEXT,
    verified     INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    error        TEXT
);

CREATE TABLE import_runs (
    id                 INTEGER PRIMARY KEY,
    started_at         TEXT NOT NULL,
    finished_at        TEXT,
    source_path        TEXT,
    source_hashes_json TEXT,
    mode               TEXT NOT NULL CHECK (mode IN ('TRIAL', 'FINAL', 'SEED')),
    counts_json        TEXT,
    status             TEXT NOT NULL CHECK (status IN ('RUNNING', 'OK', 'FAILED')),
    user_id            INTEGER REFERENCES users(id)
);

CREATE TABLE import_issues (
    id         INTEGER PRIMARY KEY,
    run_id     INTEGER NOT NULL REFERENCES import_runs(id),
    severity   TEXT NOT NULL,
    file       TEXT,
    record_no  INTEGER,
    field      TEXT,
    value      TEXT,
    problem    TEXT NOT NULL,
    action     TEXT
);
