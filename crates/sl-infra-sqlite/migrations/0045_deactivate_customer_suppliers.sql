-- F22: the legacy SET-SUPP.DAT list holds customers, but earlier imports added its rows
-- as suppliers. Deactivate those copies: created by the import, never edited, no contact
-- details, not used by any item, GRN or payable, and the same code and name as a
-- customer (the list cuts names to 30 characters). A supplier in use stays active, and a
-- deactivated one can be found with "include inactive".
UPDATE suppliers
SET is_active = 0,
    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
    updated_by = 1,
    row_version = row_version + 1
WHERE is_active = 1
  AND created_by = 1
  AND row_version = 1
  AND trim(coalesce(address1, '') || coalesce(address2, '') || coalesce(address3, '')
           || coalesce(city, '') || coalesce(contact_person, '') || coalesce(mobile, '')
           || coalesce(phone, '') || coalesce(email, '') || coalesce(bank_name, '')
           || coalesce(bank_account_no, '') || coalesce(notes, '')) = ''
  AND EXISTS (SELECT 1 FROM customers c
              WHERE c.code = suppliers.code
                AND lower(trim(substr(c.name, 1, 30))) = lower(trim(substr(suppliers.name, 1, 30))))
  AND NOT EXISTS (SELECT 1 FROM items i
                  WHERE i.preferred_supplier_id = suppliers.id OR i.last_supplier_id = suppliers.id)
  AND NOT EXISTS (SELECT 1 FROM grns g WHERE g.supplier_id = suppliers.id)
  AND NOT EXISTS (SELECT 1 FROM ap_entries a WHERE a.supplier_id = suppliers.id);
