-- 0043_masters_import_permission: F22 master-data package import from the UI.
--
-- Permission masters.import (Owner only: listed in OWNER_ONLY_PERMISSIONS). The Owner
-- role is granted it here; no other role gets it. Databases created later get the grant
-- through this migration as well.

INSERT INTO role_permissions (role_id, permission)
SELECT id, 'masters.import' FROM roles WHERE code = 'OWNER';
