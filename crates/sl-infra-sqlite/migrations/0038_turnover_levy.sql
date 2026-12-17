-- 0038_turnover_levy: F17-FR-002 turnover levy tax kind (TURNOVER_LEVY).
--
-- A turnover levy is a rate on the period's sales turnover, not on lines. Its code
-- takes effective-dated rates like a standard code (tax_rates is unchanged), carries
-- no line tax and is refused as a line's tax code (sl_domain::tax::TaxKind).
--
-- tax_codes is rebuilt because its CHECK on kind cannot be altered in place. Ids are
-- kept, so every reference from the item, party, GRN and return lines, the tax rates
-- and document_tax_lines is unchanged.
--
-- The swap runs inside the migration transaction. Foreign keys are deferred: dropping
-- the parent counts the child rows that point at it (the tax_rates seed rows do), and
-- re-inserting each parent row with its id clears that count again. A reference that
-- is still dangling at commit still fails the migration.

PRAGMA defer_foreign_keys = ON;

CREATE TEMP TABLE tax_codes_bak AS SELECT * FROM tax_codes;

DROP TABLE tax_codes;

CREATE TABLE tax_codes (
    id                INTEGER PRIMARY KEY,
    code              TEXT NOT NULL UNIQUE
                      CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 10),
    name              TEXT NOT NULL CHECK (length(trim(name)) > 0),
    kind              TEXT NOT NULL
                      CHECK (kind IN ('STANDARD', 'ZERO_RATED', 'EXEMPT', 'OUT_OF_SCOPE',
                                      'TURNOVER_LEVY')),
    output_account_id INTEGER REFERENCES gl_accounts(id),
    input_account_id  INTEGER REFERENCES gl_accounts(id),
    recoverable       INTEGER NOT NULL DEFAULT 1 CHECK (recoverable IN (0, 1)),
    is_active         INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at        TEXT NOT NULL,
    created_by        INTEGER REFERENCES users(id),
    updated_at        TEXT,
    updated_by        INTEGER REFERENCES users(id),
    row_version       INTEGER NOT NULL DEFAULT 1 CHECK (row_version >= 1)
);

INSERT INTO tax_codes (id, code, name, kind, output_account_id, input_account_id,
                       recoverable, is_active, created_at, created_by, updated_at,
                       updated_by, row_version)
SELECT id, code, name, kind, output_account_id, input_account_id,
       recoverable, is_active, created_at, created_by, updated_at,
       updated_by, row_version
FROM tax_codes_bak;

DROP TABLE tax_codes_bak;
