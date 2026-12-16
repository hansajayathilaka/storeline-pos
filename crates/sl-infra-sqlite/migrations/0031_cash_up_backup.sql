-- 0031_cash_up_backup: F06 cash-up (F06-FR-041) for UI wiring slice 7.
--
-- A cash-up is one user's count of the till for one business day. It is append-only:
-- once posted it is never changed or deleted (rule 3). A difference between the count
-- and the expected cash posts one journal to Cash over/short after a supervisor
-- approval. A zero difference posts no journal and needs no approval. One posted
-- cash-up per user and day (UNIQUE below).
--
-- F20 backups need no table here: the history is `backup_runs` (migration 0003).

CREATE TABLE cash_ups (
    id                 INTEGER PRIMARY KEY,
    business_date      TEXT NOT NULL
                       CHECK (business_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    user_id            INTEGER NOT NULL REFERENCES users(id),
    expected_cash      INTEGER NOT NULL,
    counted_cash       INTEGER NOT NULL CHECK (counted_cash >= 0),
    difference         INTEGER NOT NULL,
    denominations_json TEXT NOT NULL,
    note               TEXT CHECK (note IS NULL OR length(note) <= 200),
    approval_id        INTEGER REFERENCES approvals(id),
    approved_by        INTEGER REFERENCES users(id),
    journal_entry_id   INTEGER REFERENCES journal_entries(id),
    client_request_id  TEXT NOT NULL UNIQUE
                       CHECK (length(trim(client_request_id)) BETWEEN 1 AND 64),
    posted_at          TEXT NOT NULL,
    posted_by          INTEGER NOT NULL REFERENCES users(id),
    UNIQUE (business_date, user_id),
    CHECK (difference = counted_cash - expected_cash),
    CHECK (difference = 0 OR (journal_entry_id IS NOT NULL AND approval_id IS NOT NULL
                              AND approved_by IS NOT NULL)),
    CHECK (difference <> 0 OR (journal_entry_id IS NULL AND approval_id IS NULL))
);

CREATE TRIGGER cash_ups_no_update BEFORE UPDATE ON cash_ups
BEGIN
    SELECT RAISE(ABORT, 'cash_ups is append-only');
END;

CREATE TRIGGER cash_ups_no_delete BEFORE DELETE ON cash_ups
BEGIN
    SELECT RAISE(ABORT, 'cash_ups is append-only');
END;
