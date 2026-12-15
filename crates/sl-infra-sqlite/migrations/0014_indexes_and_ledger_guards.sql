-- 0014_indexes_and_ledger_guards: hot-path and foreign-key child indexes, extra
-- append-only guards on the stock and audit ledgers, name_key uniqueness for
-- reference lists, and the search row for the built-in Sundry item.

------------------------------------------------------------------------------
-- Indexes: stock card, document lines, FK children, audit lookups.
------------------------------------------------------------------------------

CREATE INDEX idx_stock_movements_item_date ON stock_movements(item_id, business_date, id);
CREATE INDEX idx_stock_movements_source ON stock_movements(source_type, source_id);
-- A movement can be reversed at most once.
CREATE UNIQUE INDEX idx_stock_movements_reversal_of ON stock_movements(reversal_of_id)
    WHERE reversal_of_id IS NOT NULL;

CREATE UNIQUE INDEX idx_sales_invoice_lines_invoice_line ON sales_invoice_lines(invoice_id, line_no);
CREATE INDEX idx_sales_tenders_invoice ON sales_tenders(invoice_id);
CREATE INDEX idx_sales_invoices_business_date ON sales_invoices(business_date);
CREATE INDEX idx_sales_invoices_customer ON sales_invoices(customer_id);

CREATE UNIQUE INDEX idx_grn_lines_grn_line ON grn_lines(grn_id, line_no);
CREATE INDEX idx_grn_extra_costs_grn ON grn_extra_costs(grn_id);

CREATE INDEX idx_cost_layer_consumptions_movement ON cost_layer_consumptions(movement_id);
CREATE INDEX idx_cost_layer_consumptions_layer ON cost_layer_consumptions(layer_id);

CREATE INDEX idx_item_barcodes_item ON item_barcodes(item_id);
CREATE INDEX idx_item_fitments_item ON item_fitments(item_id);
CREATE INDEX idx_item_fitments_vehicle_model ON item_fitments(vehicle_model_id);

CREATE INDEX idx_audit_log_entity ON audit_log(entity_type, entity_id);

CREATE INDEX idx_label_job_lines_job ON label_job_lines(job_id);

------------------------------------------------------------------------------
-- Reference lists: duplicates are judged on name_key (case, space and
-- punctuation insensitive, F03-FR-005), not on the raw name.
------------------------------------------------------------------------------

CREATE UNIQUE INDEX idx_categories_name_key ON categories(name_key);
CREATE UNIQUE INDEX idx_makes_name_key ON makes(name_key);
CREATE UNIQUE INDEX idx_vehicle_brands_name_key ON vehicle_brands(name_key);
CREATE UNIQUE INDEX idx_vehicle_models_brand_name_key ON vehicle_models(brand_id, name_key);

------------------------------------------------------------------------------
-- Stock ledger guards.
------------------------------------------------------------------------------

-- No INSERT OR REPLACE over an existing movement (by id or by reversal target).
CREATE TRIGGER stock_movements_no_replace BEFORE INSERT ON stock_movements
WHEN EXISTS (SELECT 1 FROM stock_movements m
             WHERE m.id = NEW.id
                OR (NEW.reversal_of_id IS NOT NULL AND m.reversal_of_id = NEW.reversal_of_id))
BEGIN
    SELECT RAISE(ABORT, 'stock_movements is append-only');
END;

-- A cost layer's identity and cost are fixed; only qty_remaining moves.
CREATE TRIGGER cost_layers_limited_update BEFORE UPDATE ON cost_layers
WHEN NEW.id IS NOT OLD.id
  OR NEW.item_id IS NOT OLD.item_id
  OR NEW.business_date IS NOT OLD.business_date
  OR NEW.source_movement_id IS NOT OLD.source_movement_id
  OR NEW.unit_cost IS NOT OLD.unit_cost
  OR NEW.qty_in IS NOT OLD.qty_in
BEGIN
    SELECT RAISE(ABORT, 'cost_layers: only qty_remaining may change');
END;

CREATE TRIGGER cost_layers_no_delete BEFORE DELETE ON cost_layers
BEGIN
    SELECT RAISE(ABORT, 'cost_layers is append-only');
END;

-- Replaces the 0008 trigger: also covers id, compares with IS NOT, and lets a
-- consumption be settled exactly once (settled_by_layer_id and settled_at set
-- together, never changed afterwards).
DROP TRIGGER cost_layer_consumptions_limited_update;

CREATE TRIGGER cost_layer_consumptions_limited_update BEFORE UPDATE ON cost_layer_consumptions
WHEN NEW.id IS NOT OLD.id
  OR NEW.movement_id IS NOT OLD.movement_id
  OR NEW.layer_id IS NOT OLD.layer_id
  OR NEW.qty IS NOT OLD.qty
  OR NEW.unit_cost IS NOT OLD.unit_cost
  OR NEW.unit_cost_e4 IS NOT OLD.unit_cost_e4
  OR NEW.is_unfunded IS NOT OLD.is_unfunded
  OR (OLD.settled_by_layer_id IS NOT NULL
      AND (NEW.settled_by_layer_id IS NOT OLD.settled_by_layer_id
           OR NEW.settled_at IS NOT OLD.settled_at))
  OR ((NEW.settled_by_layer_id IS NULL) <> (NEW.settled_at IS NULL))
BEGIN
    SELECT RAISE(ABORT, 'cost_layer_consumptions: only an unsettled consumption may be settled, once');
END;

------------------------------------------------------------------------------
-- Audit log: every row carries its 32-byte chain hash (F21-FR-003), and no
-- INSERT OR REPLACE over an existing row.
------------------------------------------------------------------------------

CREATE TRIGGER audit_log_insert_guard BEFORE INSERT ON audit_log
WHEN NEW.hash IS NULL
  OR typeof(NEW.hash) <> 'blob'
  OR length(NEW.hash) <> 32
  OR EXISTS (SELECT 1 FROM audit_log a WHERE a.id = NEW.id)
BEGIN
    SELECT RAISE(ABORT, 'audit_log: hash is required and rows are append-only');
END;

------------------------------------------------------------------------------
-- The built-in Sundry item (0006) must be findable by search (F04-FR-010).
------------------------------------------------------------------------------

INSERT INTO items_fts (rowid, code, part_no, description, make, category, vehicles, bin_location, barcodes)
SELECT id, code, part_no, description, NULL, NULL, NULL, bin_location, NULL
FROM items
WHERE id = 1 AND NOT EXISTS (SELECT 1 FROM items_fts WHERE rowid = 1);
