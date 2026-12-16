-- 0032_backup_maintenance: F20 backups, restore and maintenance (UI wiring slice 8).
--
-- backup_runs (migration 0003) keeps one row per backup. Its row is still written once;
-- the only later changes are the verification result (as before) and the rotation time:
--   audit_seq  the highest audit_log id the copy holds. An automatic backup on app close
--              is due when the audit log has moved past the last good copy (F20-FR-001).
--   pruned_at  when rotation (F20-FR-003) removed the file. The row stays as history.
--
-- Permissions: integrity.run (Owner, Manager) and maintenance.run (Owner only). Owner
-- also keeps backup.restore and the backup settings through the existing grants.

ALTER TABLE backup_runs ADD COLUMN audit_seq INTEGER CHECK (audit_seq IS NULL OR audit_seq >= 0);
ALTER TABLE backup_runs ADD COLUMN pruned_at TEXT;

INSERT INTO role_permissions (role_id, permission)
SELECT id, 'integrity.run' FROM roles WHERE code IN ('OWNER', 'MANAGER');

INSERT INTO role_permissions (role_id, permission)
SELECT id, 'maintenance.run' FROM roles WHERE code = 'OWNER';
