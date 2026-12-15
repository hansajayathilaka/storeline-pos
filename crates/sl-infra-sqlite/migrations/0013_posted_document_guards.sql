-- 0013_posted_document_guards: make posted invoices and GRNs immutable (rule 3,
-- F06, F13-FR-012) and let DRAFT documents be edited.
--
-- Posting flow these triggers assume: insert the header as DRAFT, add its lines
-- (and tenders / extra costs), then flip the header to POSTED in the same
-- transaction. After that only these changes are allowed:
--   sales_invoices: printed_count may increase; POSTED -> VOID with void_reason,
--                   voided_by and voided_at set. A VOID invoice never changes.
--   grns:           printed_count may increase; POSTED -> REVERSED. A REVERSED
--                   GRN never changes.
-- Child rows (lines, tenders, extra costs) may be inserted, updated or deleted
-- only while the parent is DRAFT. Every column comparison uses IS / IS NOT so a
-- NULL never slips through.
--
-- The "no replace" checks stop INSERT OR REPLACE from deleting a posted row
-- through a key conflict (delete triggers do not fire on REPLACE unless
-- recursive_triggers is on).

------------------------------------------------------------------------------
-- Sales invoices
------------------------------------------------------------------------------

DROP TRIGGER sales_invoices_posted_immutable;
DROP TRIGGER sales_invoice_lines_no_update;
DROP TRIGGER sales_invoice_lines_no_delete;
DROP TRIGGER sales_tenders_no_update;
DROP TRIGGER sales_tenders_no_delete;

CREATE TRIGGER sales_invoices_insert_guard BEFORE INSERT ON sales_invoices
WHEN NEW.status IS NOT 'DRAFT'
  OR NEW.printed_count < 0
  OR NEW.void_reason IS NOT NULL
  OR NEW.voided_by IS NOT NULL
  OR NEW.voided_at IS NOT NULL
  OR EXISTS (SELECT 1 FROM sales_invoices s
             WHERE s.status <> 'DRAFT'
               AND (s.id = NEW.id
                    OR s.number = NEW.number
                    OR s.client_request_id = NEW.client_request_id))
BEGIN
    SELECT RAISE(ABORT, 'sales_invoices: insert as DRAFT only, and never over a posted invoice');
END;

CREATE TRIGGER sales_invoices_draft_update BEFORE UPDATE ON sales_invoices
WHEN OLD.status = 'DRAFT' AND (
       NEW.id IS NOT OLD.id
    OR NEW.status NOT IN ('DRAFT', 'POSTED')
    OR NEW.printed_count < OLD.printed_count
    OR NEW.void_reason IS NOT NULL
    OR NEW.voided_by IS NOT NULL
    OR NEW.voided_at IS NOT NULL
    OR (NEW.status = 'POSTED'
        AND (NEW.number IS NULL OR NEW.posted_at IS NULL OR NEW.posted_by IS NULL))
)
BEGIN
    SELECT RAISE(ABORT, 'sales_invoices: a DRAFT may only be edited or posted with number, posted_at and posted_by');
END;

CREATE TRIGGER sales_invoices_posted_immutable BEFORE UPDATE ON sales_invoices
WHEN OLD.status <> 'DRAFT' AND (
       OLD.status = 'VOID'
    OR NEW.status NOT IN ('POSTED', 'VOID')
    OR NEW.printed_count < OLD.printed_count
    OR (NEW.status = 'POSTED' AND (NEW.void_reason IS NOT NULL
                                   OR NEW.voided_by IS NOT NULL
                                   OR NEW.voided_at IS NOT NULL))
    OR (NEW.status = 'VOID' AND (NEW.void_reason IS NULL
                                 OR length(trim(NEW.void_reason)) = 0
                                 OR NEW.voided_by IS NULL
                                 OR NEW.voided_at IS NULL))
    OR NEW.id IS NOT OLD.id
    OR NEW.number IS NOT OLD.number
    OR NEW.business_date IS NOT OLD.business_date
    OR NEW.customer_id IS NOT OLD.customer_id
    OR NEW.customer_name IS NOT OLD.customer_name
    OR NEW.customer_address IS NOT OLD.customer_address
    OR NEW.customer_phone IS NOT OLD.customer_phone
    OR NEW.salesperson_user_id IS NOT OLD.salesperson_user_id
    OR NEW.mechanic_id IS NOT OLD.mechanic_id
    OR NEW.gross IS NOT OLD.gross
    OR NEW.line_discount_total IS NOT OLD.line_discount_total
    OR NEW.invoice_discount IS NOT OLD.invoice_discount
    OR NEW.tax_total IS NOT OLD.tax_total
    OR NEW.rounding IS NOT OLD.rounding
    OR NEW.net_total IS NOT OLD.net_total
    OR NEW.paid_total IS NOT OLD.paid_total
    OR NEW.on_account IS NOT OLD.on_account
    OR NEW.change_given IS NOT OLD.change_given
    OR NEW.cost_total IS NOT OLD.cost_total
    OR NEW.vehicle_no IS NOT OLD.vehicle_no
    OR NEW.notes IS NOT OLD.notes
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.posted_by IS NOT OLD.posted_by
    OR NEW.approval_id IS NOT OLD.approval_id
    OR NEW.client_request_id IS NOT OLD.client_request_id
    OR NEW.created_at IS NOT OLD.created_at
    OR NEW.created_by IS NOT OLD.created_by
)
BEGIN
    SELECT RAISE(ABORT, 'sales_invoices: posted invoice is immutable');
END;

CREATE TRIGGER sales_invoices_no_delete BEFORE DELETE ON sales_invoices
WHEN OLD.status <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_invoices: only a DRAFT invoice may be deleted');
END;

CREATE TRIGGER sales_invoice_lines_insert_guard BEFORE INSERT ON sales_invoice_lines
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) IS NOT 'DRAFT'
  OR EXISTS (SELECT 1 FROM sales_invoice_lines l
             JOIN sales_invoices i ON i.id = l.invoice_id
             WHERE l.id = NEW.id AND i.status <> 'DRAFT')
BEGIN
    SELECT RAISE(ABORT, 'sales_invoice_lines: lines may only be added to a DRAFT invoice');
END;

CREATE TRIGGER sales_invoice_lines_update_guard BEFORE UPDATE ON sales_invoice_lines
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) IS NOT 'DRAFT'
  OR (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_invoice_lines: lines of a posted invoice are immutable');
END;

CREATE TRIGGER sales_invoice_lines_delete_guard BEFORE DELETE ON sales_invoice_lines
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_invoice_lines: lines of a posted invoice are immutable');
END;

CREATE TRIGGER sales_tenders_insert_guard BEFORE INSERT ON sales_tenders
WHEN (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) IS NOT 'DRAFT'
  OR EXISTS (SELECT 1 FROM sales_tenders t
             JOIN sales_invoices i ON i.id = t.invoice_id
             WHERE t.id = NEW.id AND i.status <> 'DRAFT')
BEGIN
    SELECT RAISE(ABORT, 'sales_tenders: tenders may only be added to a DRAFT invoice');
END;

CREATE TRIGGER sales_tenders_update_guard BEFORE UPDATE ON sales_tenders
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) IS NOT 'DRAFT'
  OR (SELECT status FROM sales_invoices WHERE id = NEW.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_tenders: tenders of a posted invoice are immutable');
END;

CREATE TRIGGER sales_tenders_delete_guard BEFORE DELETE ON sales_tenders
WHEN (SELECT status FROM sales_invoices WHERE id = OLD.invoice_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'sales_tenders: tenders of a posted invoice are immutable');
END;

------------------------------------------------------------------------------
-- Goods receiving notes
------------------------------------------------------------------------------

DROP TRIGGER grn_lines_no_update;
DROP TRIGGER grn_lines_no_delete;
DROP TRIGGER grn_extra_costs_no_update;
DROP TRIGGER grn_extra_costs_no_delete;

CREATE TRIGGER grns_insert_guard BEFORE INSERT ON grns
WHEN NEW.status IS NOT 'DRAFT'
  OR NEW.printed_count < 0
  OR EXISTS (SELECT 1 FROM grns g
             WHERE g.status <> 'DRAFT'
               AND (g.id = NEW.id
                    OR g.number = NEW.number
                    OR g.client_request_id = NEW.client_request_id))
BEGIN
    SELECT RAISE(ABORT, 'grns: insert as DRAFT only, and never over a posted GRN');
END;

CREATE TRIGGER grns_draft_update BEFORE UPDATE ON grns
WHEN OLD.status = 'DRAFT' AND (
       NEW.id IS NOT OLD.id
    OR NEW.status NOT IN ('DRAFT', 'POSTED')
    OR NEW.printed_count < OLD.printed_count
    OR (NEW.status = 'POSTED'
        AND (NEW.number IS NULL OR NEW.posted_at IS NULL OR NEW.posted_by IS NULL))
)
BEGIN
    SELECT RAISE(ABORT, 'grns: a DRAFT may only be edited or posted with number, posted_at and posted_by');
END;

CREATE TRIGGER grns_posted_immutable BEFORE UPDATE ON grns
WHEN OLD.status <> 'DRAFT' AND (
       OLD.status = 'REVERSED'
    OR NEW.status NOT IN ('POSTED', 'REVERSED')
    OR NEW.printed_count < OLD.printed_count
    OR NEW.id IS NOT OLD.id
    OR NEW.number IS NOT OLD.number
    OR NEW.business_date IS NOT OLD.business_date
    OR NEW.supplier_id IS NOT OLD.supplier_id
    OR NEW.supplier_name IS NOT OLD.supplier_name
    OR NEW.supplier_invoice_no IS NOT OLD.supplier_invoice_no
    OR NEW.supplier_invoice_date IS NOT OLD.supplier_invoice_date
    OR NEW.supplier_invoice_total IS NOT OLD.supplier_invoice_total
    OR NEW.payment_type IS NOT OLD.payment_type
    OR NEW.gross IS NOT OLD.gross
    OR NEW.discount_total IS NOT OLD.discount_total
    OR NEW.net_total IS NOT OLD.net_total
    OR NEW.extra_cost_total IS NOT OLD.extra_cost_total
    OR NEW.tax_total IS NOT OLD.tax_total
    OR NEW.grand_total IS NOT OLD.grand_total
    OR NEW.notes IS NOT OLD.notes
    OR NEW.posted_at IS NOT OLD.posted_at
    OR NEW.posted_by IS NOT OLD.posted_by
    OR NEW.client_request_id IS NOT OLD.client_request_id
    OR NEW.created_at IS NOT OLD.created_at
    OR NEW.created_by IS NOT OLD.created_by
)
BEGIN
    SELECT RAISE(ABORT, 'grns: posted GRN is immutable');
END;

CREATE TRIGGER grns_no_delete BEFORE DELETE ON grns
WHEN OLD.status <> 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'grns: only a DRAFT GRN may be deleted');
END;

CREATE TRIGGER grn_lines_insert_guard BEFORE INSERT ON grn_lines
WHEN (SELECT status FROM grns WHERE id = NEW.grn_id) IS NOT 'DRAFT'
  OR EXISTS (SELECT 1 FROM grn_lines l
             JOIN grns g ON g.id = l.grn_id
             WHERE l.id = NEW.id AND g.status <> 'DRAFT')
BEGIN
    SELECT RAISE(ABORT, 'grn_lines: lines may only be added to a DRAFT GRN');
END;

CREATE TRIGGER grn_lines_update_guard BEFORE UPDATE ON grn_lines
WHEN (SELECT status FROM grns WHERE id = OLD.grn_id) IS NOT 'DRAFT'
  OR (SELECT status FROM grns WHERE id = NEW.grn_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'grn_lines: lines of a posted GRN are immutable');
END;

CREATE TRIGGER grn_lines_delete_guard BEFORE DELETE ON grn_lines
WHEN (SELECT status FROM grns WHERE id = OLD.grn_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'grn_lines: lines of a posted GRN are immutable');
END;

CREATE TRIGGER grn_extra_costs_insert_guard BEFORE INSERT ON grn_extra_costs
WHEN (SELECT status FROM grns WHERE id = NEW.grn_id) IS NOT 'DRAFT'
  OR EXISTS (SELECT 1 FROM grn_extra_costs c
             JOIN grns g ON g.id = c.grn_id
             WHERE c.id = NEW.id AND g.status <> 'DRAFT')
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs: extra costs may only be added to a DRAFT GRN');
END;

CREATE TRIGGER grn_extra_costs_update_guard BEFORE UPDATE ON grn_extra_costs
WHEN (SELECT status FROM grns WHERE id = OLD.grn_id) IS NOT 'DRAFT'
  OR (SELECT status FROM grns WHERE id = NEW.grn_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs: extra costs of a posted GRN are immutable');
END;

CREATE TRIGGER grn_extra_costs_delete_guard BEFORE DELETE ON grn_extra_costs
WHEN (SELECT status FROM grns WHERE id = OLD.grn_id) IS NOT 'DRAFT'
BEGIN
    SELECT RAISE(ABORT, 'grn_extra_costs: extra costs of a posted GRN are immutable');
END;
