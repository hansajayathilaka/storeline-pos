-- 0015_role_permission_implications: complete the split of the two "◐" (limited)
-- permissions from users-and-roles §2.
--
-- 0012 granted the limited permissions customers.create and reports.sales.own_day
-- to the Cashier only. A service that checks the limited permission must also let
-- in every role that holds the full one, so the full permission implies the
-- limited one and both are stored explicitly:
--   customers.edit  => customers.create
--   reports.sales   => reports.sales.own_day
--
-- Wildcard grants (`sales.quotation.*`, `settings.*`, `users.*`, `roles.*`) are
-- stored as written and matched when a permission is checked: `area.*` allows
-- every permission that starts with `area.` (sl-domain PermissionSet::allows).
-- They are never expanded at seed time.

INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'customers.create' FROM role_permissions WHERE permission = 'customers.edit'
UNION
SELECT role_id, 'reports.sales.own_day' FROM role_permissions WHERE permission = 'reports.sales'
EXCEPT
SELECT role_id, permission FROM role_permissions;
