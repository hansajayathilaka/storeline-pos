// F20 backups, restore and maintenance: UI mirrors of the sl-contract DTOs (crates/sl-contract/src/backup.rs).
// The bridge fills in the `client_request_id` of create-style commands, so the screen never sends one.
import type { BackupInfo } from './auth';

/** `backup_list`: the history (newest first), the primary folder and whether a restore waits. */
export interface BackupListView {
  backups: BackupInfo[];
  primary_folder: string;
  restore_pending: boolean;
}

export interface BackupIdRequest {
  id: number;
}

export interface RowCount {
  table: string;
  count: number;
}

/** `backup_manifest_get`: what a backup holds, shown before a restore. */
export interface BackupManifestView {
  id: number;
  file_name: string | null;
  created_at: string;
  app_version: string;
  schema_version: number;
  sha256: string | null;
  size_bytes: number;
  integrity_check: string;
  row_counts: RowCount[];
}

/** `backup_test_restore`: the copy was opened read only and checked. */
export interface BackupTestRestoreResponse {
  id: number;
  ok: boolean;
  problems: string[];
  row_count_mismatches: string[];
  row_counts: RowCount[];
  checked_at: string;
}

/** `backup_restore` (UI request): the backup to restore. */
export interface BackupRestoreRequest {
  id: number;
}

/** `backup_restore`: the restore waits for a restart; `safety` is the copy taken first. */
export interface BackupRestoreResponse {
  restart_required: boolean;
  backup: BackupInfo;
  safety: BackupInfo;
  message: string;
}

/** `backup_settings_get` / `backup_settings_update`: Owner only. */
export interface BackupSettings {
  auto_time: string;
  primary_folder: string;
  /** Up to two extra folders; an empty string means not set. */
  extra_folders: string[];
  keep_daily: number;
  keep_weekly: number;
  keep_monthly: number;
}

export interface BackupSettingsUpdateRequest {
  auto_time: string;
  extra_folders: string[];
  keep_daily: number;
  keep_weekly: number;
  keep_monthly: number;
}

/** One integrity check (IC-1…IC-12, or a structural check) and what it found. */
export interface IntegrityCheckRow {
  check: string;
  ok: boolean;
  problems: string[];
}

/** `integrity_check_run`: the report. Nothing is changed. */
export interface IntegrityRunResponse {
  ok: boolean;
  problem_count: number;
  checks: IntegrityCheckRow[];
  ran_at: string;
}

export interface MaintenanceStep {
  name: string;
  ok: boolean;
  detail: string;
}

/** `maintenance_run`: the steps that ran, in order. */
export interface MaintenanceRunResponse {
  steps: MaintenanceStep[];
  ran_at: string;
}
