-- 0021_grn_link_guards: a POSTED GRN keeps its journal links (F13-FR-010, F13-FR-012).
--
-- 0013 froze the content of a POSTED GRN, but not its journal links: a POSTED
-- GRN's `journal_entry_id` and its reversal columns could still change. This adds
-- a trigger for that. The reversal (POSTED -> REVERSED) is the one change that
-- sets the reversal columns, so they may be set only on that transition, and
-- every reversal column must be set then. 0013 and 0019 are not edited (rule 3).

CREATE TRIGGER grns_posted_links_frozen BEFORE UPDATE ON grns
WHEN OLD.status = 'POSTED' AND (
       NEW.journal_entry_id IS NOT OLD.journal_entry_id
    OR (NEW.status = 'POSTED' AND (
           NEW.reversal_journal_entry_id IS NOT OLD.reversal_journal_entry_id
        OR NEW.reversed_at IS NOT OLD.reversed_at
        OR NEW.reversed_by IS NOT OLD.reversed_by
        OR NEW.reversal_reason IS NOT OLD.reversal_reason))
    OR (NEW.status = 'REVERSED' AND (
           NEW.reversal_journal_entry_id IS NULL
        OR NEW.reversed_at IS NULL
        OR NEW.reversed_by IS NULL
        OR NEW.reversal_reason IS NULL))
)
BEGIN
    SELECT RAISE(ABORT, 'grns: the journal links of a posted GRN are frozen');
END;
