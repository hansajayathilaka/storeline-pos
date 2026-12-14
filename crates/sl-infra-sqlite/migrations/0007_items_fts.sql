-- 0007_items_fts: FTS5 search index over the item catalogue (F04-FR-010).
--
-- Maintained by the item repository in the same transaction as the row write
-- (not via triggers: the row needs joins over make, category, fitments and
-- barcodes). rowid is set to items.id.

CREATE VIRTUAL TABLE items_fts USING fts5(
    code,
    part_no,
    description,
    make,
    category,
    vehicles,
    bin_location,
    barcodes,
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3 4'
);
