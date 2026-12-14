-- 0001_auth: users, roles, permissions, sessions, approvals, idempotency (F01).

CREATE TABLE users (
    id                          INTEGER PRIMARY KEY,
    code                        TEXT NOT NULL UNIQUE
                                CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 20),
    full_name                   TEXT NOT NULL,
    password_hash               TEXT,
    pin_hash                    TEXT,
    is_system                   INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1)),
    failed_attempts             INTEGER NOT NULL DEFAULT 0,
    locked_until                TEXT,
    default_printer_profile_id  INTEGER,
    last_login_at               TEXT,
    created_at                  TEXT NOT NULL,
    created_by                  INTEGER NOT NULL REFERENCES users(id),
    updated_at                  TEXT,
    updated_by                  INTEGER REFERENCES users(id),
    row_version                 INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active                   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE roles (
    id              INTEGER PRIMARY KEY,
    code            TEXT NOT NULL UNIQUE
                    CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 20),
    name            TEXT NOT NULL,
    is_system       INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1)),
    allow_pin_login INTEGER NOT NULL DEFAULT 1 CHECK (allow_pin_login IN (0, 1)),
    idle_minutes    INTEGER NOT NULL DEFAULT 60,
    backdate_days   INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    created_by      INTEGER NOT NULL REFERENCES users(id),
    updated_at      TEXT,
    updated_by      INTEGER REFERENCES users(id),
    row_version     INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1),
    is_active       INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE role_permissions (
    role_id     INTEGER NOT NULL REFERENCES roles(id),
    permission  TEXT NOT NULL,
    PRIMARY KEY (role_id, permission)
);

CREATE TABLE user_roles (
    user_id INTEGER NOT NULL REFERENCES users(id),
    role_id INTEGER NOT NULL REFERENCES roles(id),
    PRIMARY KEY (user_id, role_id)
);

CREATE TABLE sessions (
    id            INTEGER PRIMARY KEY,
    token_hash    BLOB NOT NULL UNIQUE,
    user_id       INTEGER NOT NULL REFERENCES users(id),
    client        TEXT,
    started_at    TEXT NOT NULL,
    last_seen_at  TEXT NOT NULL,
    ended_at      TEXT,
    end_reason    TEXT CHECK (end_reason IN ('LOGOUT', 'IDLE', 'RESTART', 'SWITCH'))
);

CREATE TABLE owner_recovery (
    id          INTEGER PRIMARY KEY,
    code_hash   BLOB NOT NULL,
    created_at  TEXT NOT NULL,
    used_at     TEXT
);

CREATE TABLE approvals (
    id                INTEGER PRIMARY KEY,
    token_hash        BLOB NOT NULL UNIQUE,
    action            TEXT NOT NULL,
    approver_id       INTEGER NOT NULL REFERENCES users(id),
    requested_by      INTEGER NOT NULL REFERENCES users(id),
    reason            TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    expires_at        TEXT NOT NULL,
    used_at           TEXT,
    used_source_type  TEXT,
    used_source_id    INTEGER
);

CREATE TABLE idempotency_keys (
    client_request_id  TEXT PRIMARY KEY,
    command            TEXT NOT NULL,
    user_id            INTEGER NOT NULL REFERENCES users(id),
    response_json      TEXT NOT NULL,
    created_at         TEXT NOT NULL
);

-- Reserved, non-login SYSTEM user (id 1): used as created_by for migrations,
-- seeds and scheduled jobs (D-5). It has no secrets so it can never log in.
INSERT INTO users
    (id, code, full_name, password_hash, pin_hash, is_system, created_at, created_by)
VALUES
    (1, 'SYSTEM', 'System', NULL, NULL, 1, '2000-01-01T00:00:00Z', 1);
