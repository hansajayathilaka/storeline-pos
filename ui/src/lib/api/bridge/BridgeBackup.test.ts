// BridgeTransport tests for F20 backups: the list is the whole view (history, primary folder, restore
// flag); create-style commands send a client_request_id; a verify returns the stored result, including a
// failed check; restore, test restore, settings, integrity and maintenance pass their arguments through.
import { describe, expect, it } from 'vitest';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend, backendError } from './testing';
import type { BackupInfo } from '../contract/auth';
import type { BackupListView } from '../contract/backup';
import type { BackupRunResult } from '../contract/p1';
import type { BackendResponse } from './backend';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => 'req-backup-1');
}

type BBackup = BackendResponse<'backup_run'>['info'];

function backup(over: Partial<BBackup> = {}): BBackup {
  return {
    id: 1,
    finished_at: '2026-12-15T04:30:00.000Z',
    ok: true,
    size_bytes: 40_960,
    kind: 'MANUAL',
    file_name: 'shop_20261215_1000.bmbak',
    sha256: 'ab12',
    verified: true,
    error: null,
    targets: ['/data/backups'],
    pruned: false,
    ...over,
  };
}

describe('F20 backups', () => {
  it('backup_list returns the whole view: history, primary folder and the restore flag', async () => {
    const backend = new FakeBackend().on('backup_list', () => ({
      backups: [backup({ id: 2 }), backup({ id: 1, kind: 'PRE_UPGRADE' })],
      primary_folder: '/data/backups',
      restore_pending: true,
    }));
    const view = await bridge(backend).call<unknown, BackupListView>('backup_list', {});
    expect(view.backups.map((b) => b.id)).toEqual([2, 1]);
    expect(view.backups[1]?.kind).toBe('PRE_UPGRADE');
    expect(view.primary_folder).toBe('/data/backups');
    expect(view.restore_pending).toBe(true);
    expect(backend.sent()).toEqual(['backup_list']);
  });

  it('backup_run sends a client_request_id and returns the backup with its warnings', async () => {
    const backend = new FakeBackend().on('backup_run', (req) => {
      expect(req).toEqual({ client_request_id: 'req-backup-1' });
      return { info: backup({ id: 3 }), warnings: ['extra folder E:\\ is not reachable'] };
    });
    const res = await bridge(backend).call<unknown, BackupRunResult>('backup_run', {});
    expect(res.info.id).toBe(3);
    expect(res.info.verified).toBe(true);
    expect(res.warnings).toEqual(['extra folder E:\\ is not reachable']);
    expect(backend.count('backup_run')).toBe(1);
  });

  it('backup_restore sends the id and a client_request_id', async () => {
    const backend = new FakeBackend().on('backup_restore', (req) => {
      expect(req).toEqual({ id: 3, client_request_id: 'req-backup-1' });
      return {
        restart_required: true,
        backup: backup({ id: 3 }),
        safety: backup({ id: 4 }),
        message: 'ok',
      };
    });
    const res = await bridge(backend).call<unknown, { restart_required: boolean }>(
      'backup_restore',
      {
        id: 3,
      },
    );
    expect(res.restart_required).toBe(true);
  });

  it('backup_test_restore, manifest and settings pass their arguments through', async () => {
    const backend = new FakeBackend()
      .on('backup_test_restore', (req) => {
        expect(req).toEqual({ id: 3 });
        return {
          id: 3,
          ok: true,
          problems: [],
          row_count_mismatches: [],
          row_counts: [],
          checked_at: 'now',
        };
      })
      .on('backup_manifest_get', (req) => {
        expect(req).toEqual({ id: 3 });
        return {
          id: 3,
          file_name: null,
          created_at: 'now',
          app_version: '0.1.0',
          schema_version: 32,
          sha256: null,
          size_bytes: 0,
          integrity_check: 'ok',
          row_counts: [],
        };
      })
      .on('backup_settings_update', (req) => ({
        ...req,
        primary_folder: '/data/backups',
      }));
    const b = bridge(backend);
    expect(await b.call<unknown, { ok: boolean }>('backup_test_restore', { id: 3 })).toMatchObject({
      ok: true,
    });
    await b.call('backup_manifest_get', { id: 3 });
    const saved = {
      auto_time: '13:00',
      extra_folders: ['', ''],
      keep_daily: 7,
      keep_weekly: 4,
      keep_monthly: 12,
    };
    expect(await b.call('backup_settings_update', saved)).toMatchObject(saved);
  });

  it('integrity_check_run and maintenance_run: maintenance sends a client_request_id', async () => {
    const backend = new FakeBackend()
      .on('integrity_check_run', () => ({ ok: true, problem_count: 0, checks: [], ran_at: 'now' }))
      .on('maintenance_run', (req) => {
        expect(req).toEqual({ client_request_id: 'req-backup-1' });
        return { steps: [], ran_at: 'now' };
      });
    const b = bridge(backend);
    expect(await b.call<unknown, { ok: boolean }>('integrity_check_run', {})).toMatchObject({
      ok: true,
    });
    await b.call('maintenance_run', {});
    expect(backend.count('maintenance_run')).toBe(1);
  });

  it('backup_verify sends the backup id and returns a failed check with its reason', async () => {
    const backend = new FakeBackend().on('backup_verify', (req) => {
      expect(req).toEqual({ id: 3 });
      return backup({ id: 3, verified: false, ok: false, error: 'backup file sha256 mismatch' });
    });
    const res = await bridge(backend).call<unknown, BackupInfo>('backup_verify', { id: 3 });
    expect(res.verified).toBe(false);
    expect(res.ok).toBe(false);
    expect(res.error).toBe('backup file sha256 mismatch');
  });

  it('a backup that cannot be written reaches the screen as a fault', async () => {
    const backend = new FakeBackend().on('backup_run', () => {
      throw backendError('INTERNAL', 'the backup failed: disk full');
    });
    await expect(bridge(backend).call('backup_run', {})).rejects.toMatchObject({
      code: 'INTERNAL',
      message: 'the backup failed: disk full',
    });
  });
});
