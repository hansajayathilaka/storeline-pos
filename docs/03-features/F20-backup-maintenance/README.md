# F20 — Backup, Restore & Maintenance

## 1. Purpose
Never lose shop data, recover quickly, and keep the database healthy.

## 2. Actors
Owner (restore, settings), any user (manual backup), system (scheduled tasks).

## 3. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F20-FR-001 | **Automatic backup** daily at a set time (default 13:00) and on app close, using the SQLite online backup API (consistent while the app runs). Compressed; file name `shop_YYYYMMDD_HHMM.bmbak`; manifest with app version, schema version, row counts, SHA-256. | M |
| F20-FR-002 | **Verify** each backup: open the copy, run `PRAGMA integrity_check`, compare row counts with the manifest. Failure → alert on the dashboard and status bar. | M |
| F20-FR-003 | **Rotation**: keep 7 daily, 4 weekly, 12 monthly (settings). | M |
| F20-FR-004 | **Targets**: a primary local folder plus up to 2 more (USB drive, network folder, cloud-synced folder such as Google Drive or OneDrive). A missing target gives a warning; the primary backup is still made. | M |
| F20-FR-005 | "Backup now" (any user) and a "Backup to USB" wizard. | M |
| F20-FR-006 | **Restore** (Owner): pick a backup → show its manifest → take a safety backup of the current database → restore → restart the app. "Test restore" opens a backup read-only and runs integrity checks. The current database file is never removed before its replacement is in place, so a crash cannot leave the shop without a database file. | M |
| F20-FR-007 | Optional backup encryption with an owner passphrase. | C |
| F20-FR-008 | **Integrity checks** (see data model IC-1…IC-8) on demand and nightly; report with suggested fixes; posted data is never changed automatically. | M |
| F20-FR-009 | Maintenance: monthly `VACUUM` / `ANALYZE` when idle; search index rebuild; log clean-up. | S |
| F20-FR-010 | Automatic backup before every app upgrade that changes the database schema. | M |
| F20-FR-011 | Export all masters and documents to a CSV/XLSX zip for the owner's records. | S |

## 4. Screens
Backup status & history · Backup settings (time, targets, rotation, encryption) · Restore / test restore · Integrity check report · Maintenance.

## 5. Data
`backup_runs` (id, started_at, finished_at, kind AUTO/MANUAL/PRE_UPGRADE/SAFETY, file_path, size, sha256, targets_json, verified, error).

## 6. Backend commands
`backup_run(targets?)`, `backup_list`, `backup_verify(id)`, `backup_restore(id)`, `backup_test_restore(id)`, `backup_settings_get/update`, `integrity_check_run`, `maintenance_run`, `data_export_all`.

## 7. Acceptance criteria
- F20-AC-001 A backup taken during invoice posting is consistent (integrity ok; the invoice is either fully in or fully out).
- F20-AC-002 After 40 days of daily backups, 7 daily + 4 weekly + the monthly backups remain.
- F20-AC-003 Restore takes a safety backup first; restoring that returns the previous state.
- F20-AC-004 With the USB target unplugged, the primary backup succeeds and a warning is shown.

## 8. Status (built)
Built and tested: backup run (primary folder plus up to two extra folders, `shop_YYYYMMDD_HHMM.bmbak`, manifest with app and schema version, row counts and SHA-256, one file with no sidecars), verify (hash, `integrity_check`, row counts), rotation (7 daily, 4 weekly, 12 monthly from settings, pure rule in `sl_domain::backup_retention`), the daily and close-of-app automatic backups (`sl-host` scheduler; the first run after the set time takes today's automatic backup when none exists), restore request (Owner; safety backup first; applied at the next start by `sl-host`, the database is never removed before its replacement is in place), test restore (read only), settings (Owner only, validated), integrity report (IC-1…IC-12 grouped, report only), maintenance (search index rebuild, `ANALYZE` and `VACUUM`, log clean-up of files older than 30 days, integrity check; refused while another user is signed in).

Permissions: `backup.run` (any user), `backup.restore` (Owner), settings (`settings.*`, Owner), `integrity.run` (Owner, Manager), `maintenance.run` (Owner). Migration `0032_backup_maintenance`.

Restore is written to `backups/restore-pending.json` and the app refuses writes until it restarts. A request that cannot be applied at start-up (missing file, checksum mismatch, failed check) is set aside as `restore-pending.failed.json` and the current database is kept.

## 9. Deferred
- F20-FR-001 compression: backups are stored uncompressed (a compression dependency needs a decision).
- F20-FR-007 encryption: deferred; no passphrase handling yet.
- F20-FR-005 "Backup to USB" wizard: the extra folder settings and "Backup now" cover the targets; no separate wizard.
- F20-FR-008 nightly integrity run: integrity runs on demand only.
- F20-FR-011 `data_export_all` (CSV/XLSX zip): not built.
- Restore from the command line (`sl-cli`): not built; restore is an Owner action in the app.
- Backup on close is wired to the desktop app's exit; the server build runs the timed backup only.
