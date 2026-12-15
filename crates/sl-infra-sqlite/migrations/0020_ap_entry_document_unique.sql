-- 0020_ap_entry_document_unique: one payables row per GRN and per purchase return
-- and supplier (F13-FR-010, F13-FR-021).
--
-- A GRN writes one `GRN` row for the goods owed to its supplier, and a purchase
-- return one `PURCHASE_RETURN` row. A second row with the same document and
-- supplier would count the same value twice in the supplier balance, so the
-- database refuses it. Extra costs (`GRN_EXTRA_COST`) are one row per extra cost
-- and are not covered; reversals (`GRN_REVERSAL`) are offsets and are not covered.

CREATE UNIQUE INDEX ux_ap_entries_doc_supplier
    ON ap_entries(doc_type, doc_id, supplier_id)
    WHERE doc_type IN ('GRN', 'PURCHASE_RETURN');
