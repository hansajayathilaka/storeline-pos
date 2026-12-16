-- 0034_year_close: F16-FR-042 year-end close (slice 17).
--
-- The closing entry (source_type 'YEAR_CLOSE') is dated on the last day of the fiscal
-- year and posted into its last period (period_no 12) after every period has closed.
-- The insert guards of journal_entries and journal_lines (0017) therefore accept one
-- exception: a YEAR_CLOSE entry into period 12 while its fiscal year is still OPEN.
-- Every other posting still needs an OPEN period.
--
-- Locking is one-way and final (F16-FR-041, F16-FR-042):
--   * a fiscal year becomes LOCKED only when none of its periods is open;
--   * a LOCKED year never changes, and its periods never change (no reopen);
--   * a posting into a LOCKED year is refused, whatever its period status.

DROP TRIGGER journal_entries_insert_guard;

CREATE TRIGGER journal_entries_insert_guard BEFORE INSERT ON journal_entries
WHEN NEW.status <> 'POSTED'
  OR NOT (
       (SELECT p.status FROM gl_periods p WHERE p.id = NEW.period_id) IS 'OPEN'
    OR (NEW.source_type IS 'YEAR_CLOSE'
        AND (SELECT p.period_no FROM gl_periods p WHERE p.id = NEW.period_id) IS 12
        AND (SELECT fy.status FROM gl_periods p JOIN fiscal_years fy ON fy.id = p.fiscal_year_id
             WHERE p.id = NEW.period_id) IS 'OPEN')
  )
  OR (SELECT fy.status FROM gl_periods p JOIN fiscal_years fy ON fy.id = p.fiscal_year_id
      WHERE p.id = NEW.period_id) IS 'LOCKED'
  OR NEW.business_date < (SELECT start_date FROM gl_periods WHERE id = NEW.period_id)
  OR NEW.business_date > (SELECT end_date FROM gl_periods WHERE id = NEW.period_id)
BEGIN
    SELECT RAISE(ABORT, 'journal_entries: entries are posted only into an open period, dated inside it');
END;

DROP TRIGGER journal_lines_insert_guard;

CREATE TRIGGER journal_lines_insert_guard BEFORE INSERT ON journal_lines
WHEN (SELECT e.status FROM journal_entries e WHERE e.id = NEW.entry_id) IS NOT 'POSTED'
  OR NOT (
       (SELECT p.status FROM journal_entries e JOIN gl_periods p ON p.id = e.period_id
        WHERE e.id = NEW.entry_id) IS 'OPEN'
    OR ((SELECT e.source_type FROM journal_entries e WHERE e.id = NEW.entry_id) IS 'YEAR_CLOSE'
        AND (SELECT p.period_no FROM journal_entries e JOIN gl_periods p ON p.id = e.period_id
             WHERE e.id = NEW.entry_id) IS 12
        AND (SELECT fy.status FROM journal_entries e
             JOIN gl_periods p ON p.id = e.period_id
             JOIN fiscal_years fy ON fy.id = p.fiscal_year_id
             WHERE e.id = NEW.entry_id) IS 'OPEN')
  )
BEGIN
    SELECT RAISE(ABORT, 'journal_lines: lines are posted only to a POSTED entry in an open period');
END;

-- A period of a locked year never changes (no close, no reopen).
CREATE TRIGGER gl_periods_locked_year_guard BEFORE UPDATE ON gl_periods
WHEN (SELECT fy.status FROM fiscal_years fy WHERE fy.id = OLD.fiscal_year_id) IS 'LOCKED'
BEGIN
    SELECT RAISE(ABORT, 'gl_periods: a locked fiscal year and its periods cannot change');
END;

-- A year locks once, after all its periods are closed; a locked year never changes.
CREATE TRIGGER fiscal_years_lock_guard BEFORE UPDATE ON fiscal_years
WHEN OLD.status IS 'LOCKED'
  OR (NEW.status IS 'LOCKED'
      AND EXISTS (SELECT 1 FROM gl_periods p WHERE p.fiscal_year_id = OLD.id AND p.status IS NOT 'CLOSED'))
BEGIN
    SELECT RAISE(ABORT, 'fiscal_years: a year locks only when every period is closed, and a locked year never changes');
END;
