// Mock F20 backups for the demo and the screen tests. It keeps the backup history in the mock database
// and the settings and restore state in memory. The real rules (rotation, verification, the restart)
// are in sl-app and sl-host; the mock only answers in the same shape.
import type {
  BackupInfo,
  BackupListView,
  BackupManifestView,
  BackupRestoreResponse,
  BackupRunResult,
  BackupSettings,
  BackupTestRestoreResponse,
  IntegrityRunResponse,
  MaintenanceRunResponse,
} from '../../types';
import { fail, requirePermission, type HandlerTable } from './context';

function fakeSha(seed: number): string {
  const part = (seed * 2654435761) >>> 0;
  return `${part.toString(16).padStart(8, '0')}${'9f3c1a7e'.repeat(7)}`;
}

const PRIMARY = 'C:\\Storeline\\Backups';

const settingsState: BackupSettings = {
  auto_time: '13:00',
  primary_folder: PRIMARY,
  extra_folders: ['', ''],
  keep_daily: 7,
  keep_weekly: 4,
  keep_monthly: 12,
};

let restorePending = false;

function sorted(list: BackupInfo[]): BackupInfo[] {
  return list.slice().sort((a, b) => b.id - a.id);
}

function nowIso(ctx: { now(): number }): string {
  return new Date(ctx.now()).toISOString();
}

function newBackup(
  ctx: { now(): number; db: { backups: BackupInfo[] } },
  kind: BackupInfo['kind'],
): BackupInfo {
  const now = new Date(ctx.now());
  const stamp = now.toISOString().slice(0, 16).replace(/[-:T]/g, '');
  const id = Math.max(0, ...ctx.db.backups.map((b) => b.id)) + 1;
  const info: BackupInfo = {
    id,
    finished_at: now.toISOString(),
    ok: true,
    size_bytes: 5_100_000 + id * 13_000,
    kind,
    file_name: `shop_${stamp}.bmbak`,
    sha256: fakeSha(id),
    verified: true,
    error: null,
    targets: [PRIMARY],
    pruned: false,
  };
  ctx.db.backups.push(info);
  return info;
}

const CHECKS = [
  ...Array.from({ length: 12 }, (_, i) => `IC-${i + 1}`),
  'audit chain',
  'foreign keys',
  'sqlite integrity',
];

export const backupHandlers: HandlerTable = {
  backup_list(ctx) {
    requirePermission(ctx, 'backup.run', 'backup.restore');
    const view: BackupListView = {
      backups: sorted(ctx.db.backups).map((b) => structuredClone(b)),
      primary_folder: PRIMARY,
      restore_pending: restorePending,
    };
    return view;
  },

  backup_run(ctx) {
    requirePermission(ctx, 'backup.run', 'backup.restore');
    const info = newBackup(ctx, 'MANUAL');
    const result: BackupRunResult = {
      info: structuredClone(info),
      warnings: ['The USB target is not connected. The primary backup was saved (F20-AC-004).'],
    };
    return result;
  },

  backup_verify(ctx, req) {
    requirePermission(ctx, 'backup.run', 'backup.restore');
    const info = ctx.db.backups.find((b) => b.id === req.id);
    if (!info) fail('NOT_FOUND', 'That backup no longer exists.');
    info.verified = true;
    info.ok = true;
    return structuredClone(info);
  },

  backup_manifest_get(ctx, req) {
    requirePermission(ctx, 'backup.restore');
    const info = ctx.db.backups.find((b) => b.id === req.id);
    if (!info) fail('NOT_FOUND', 'That backup no longer exists.');
    const view: BackupManifestView = {
      id: info.id,
      file_name: info.file_name ?? null,
      created_at: info.finished_at,
      app_version: '0.1.0',
      schema_version: 32,
      sha256: info.sha256 ?? null,
      size_bytes: info.size_bytes,
      integrity_check: 'ok',
      row_counts: [
        { table: 'users', count: 3 },
        { table: 'items', count: 1240 },
        { table: 'sales_invoices', count: 412 },
        { table: 'audit_log', count: 5210 },
      ],
    };
    return view;
  },

  backup_test_restore(ctx, req) {
    requirePermission(ctx, 'backup.restore');
    const info = ctx.db.backups.find((b) => b.id === req.id);
    if (!info) fail('NOT_FOUND', 'That backup no longer exists.');
    const res: BackupTestRestoreResponse = {
      id: req.id,
      ok: true,
      problems: [],
      row_count_mismatches: [],
      row_counts: [
        { table: 'users', count: 3 },
        { table: 'items', count: 1240 },
      ],
      checked_at: nowIso(ctx),
    };
    return res;
  },

  backup_restore(ctx, req) {
    requirePermission(ctx, 'backup.restore');
    if (restorePending)
      fail('CONFLICT', 'A restore is already waiting. Close and reopen Storeline to finish it.');
    const info = ctx.db.backups.find((b) => b.id === req.id);
    if (!info) fail('NOT_FOUND', 'That backup no longer exists.');
    const safety = newBackup(ctx, 'SAFETY');
    restorePending = true;
    const res: BackupRestoreResponse = {
      restart_required: true,
      backup: structuredClone(info),
      safety: structuredClone(safety),
      message:
        'The restore starts when Storeline is closed and reopened. Changes made after this point are not kept.',
    };
    return res;
  },

  backup_settings_get(ctx) {
    requirePermission(ctx, 'settings.owner_only');
    return structuredClone(settingsState);
  },

  backup_settings_update(ctx, req) {
    requirePermission(ctx, 'settings.owner_only');
    if (req.keep_daily < 1) fail('VALIDATION', 'Keep at least one daily backup.');
    if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(req.auto_time)) {
      fail('VALIDATION', 'Use the daily backup time as HH:MM (24-hour).');
    }
    settingsState.auto_time = req.auto_time;
    settingsState.extra_folders = [req.extra_folders[0] ?? '', req.extra_folders[1] ?? ''];
    settingsState.keep_daily = req.keep_daily;
    settingsState.keep_weekly = req.keep_weekly;
    settingsState.keep_monthly = req.keep_monthly;
    return structuredClone(settingsState);
  },

  integrity_check_run(ctx) {
    requirePermission(ctx, 'integrity.run');
    const res: IntegrityRunResponse = {
      ok: true,
      problem_count: 0,
      checks: CHECKS.map((check) => ({ check, ok: true, problems: [] })),
      ran_at: nowIso(ctx),
    };
    return res;
  },

  maintenance_run(ctx) {
    requirePermission(ctx, 'maintenance.run');
    const res: MaintenanceRunResponse = {
      steps: [
        { name: 'search_index', ok: true, detail: '1240 item(s) indexed' },
        { name: 'analyze_vacuum', ok: true, detail: 'statistics updated and the file compacted' },
        { name: 'log_cleanup', ok: true, detail: '0 log file(s) older than 30 days removed' },
        { name: 'integrity', ok: true, detail: 'every check holds' },
      ],
      ran_at: nowIso(ctx),
    };
    return res;
  },
};
