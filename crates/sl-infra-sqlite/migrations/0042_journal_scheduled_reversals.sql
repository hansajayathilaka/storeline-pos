-- 0042_journal_scheduled_reversals: F16-FR-023 optional automatic reversal of a general
-- journal entry (JV-) on a chosen date.
--
-- A journal posted with a reversal date gets one row here, PENDING. On or after its date
-- the row is settled once: DONE with the reversing entry (reversal_entry_id, dated on the
-- chosen day, through the same reversal path as a manual reversal), or CANCELLED when the
-- journal was reversed by hand first. A row whose date falls in a closed period stays
-- PENDING until that period is re-opened, and is reported as blocked.
--
-- Rows are kept: the identity is frozen, a settled row is final and nothing is deleted
-- (append-only history, rule 3).

CREATE TABLE journal_scheduled_reversals (
    id                INTEGER PRIMARY KEY,
    entry_id          INTEGER NOT NULL UNIQUE REFERENCES journal_entries(id),
    reversal_date     TEXT NOT NULL
                      CHECK (reversal_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    status            TEXT NOT NULL DEFAULT 'PENDING'
                      CHECK (status IN ('PENDING', 'DONE', 'CANCELLED')),
    reversal_entry_id INTEGER REFERENCES journal_entries(id),
    scheduled_by      INTEGER NOT NULL REFERENCES users(id),
    scheduled_at      TEXT NOT NULL,
    settled_at        TEXT,
    CHECK ((status = 'DONE') = (reversal_entry_id IS NOT NULL)),
    CHECK ((status = 'PENDING') = (settled_at IS NULL))
);

CREATE INDEX journal_scheduled_reversals_due
    ON journal_scheduled_reversals (status, reversal_date);

-- The reversal date must come after the entry it reverses.
CREATE TRIGGER journal_scheduled_reversals_after_entry
BEFORE INSERT ON journal_scheduled_reversals
WHEN NEW.reversal_date <= (SELECT business_date FROM journal_entries WHERE id = NEW.entry_id)
BEGIN
    SELECT RAISE(ABORT, 'the reversal date must be after the journal date');
END;

CREATE TRIGGER journal_scheduled_reversals_identity_frozen
BEFORE UPDATE OF entry_id, reversal_date, scheduled_by, scheduled_at
ON journal_scheduled_reversals
BEGIN
    SELECT RAISE(ABORT, 'a scheduled reversal cannot change its journal or date');
END;

CREATE TRIGGER journal_scheduled_reversals_settle_once
BEFORE UPDATE OF status ON journal_scheduled_reversals
WHEN OLD.status <> 'PENDING'
BEGIN
    SELECT RAISE(ABORT, 'a settled scheduled reversal is final');
END;

CREATE TRIGGER journal_scheduled_reversals_no_delete
BEFORE DELETE ON journal_scheduled_reversals
BEGIN
    SELECT RAISE(ABORT, 'scheduled reversals are kept');
END;
