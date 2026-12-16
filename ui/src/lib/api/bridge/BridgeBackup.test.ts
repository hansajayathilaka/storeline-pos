// BridgeTransport tests for F20 backups (UI wiring slice 7): the list is the backup history, newest
// first, unwrapped from the backend's list response; a run writes one backup and returns it; a verify
// returns the stored result, including a failed check. Restore is not sent by the bridge (CLI only).
import { describe, expect, it } from 'vitest';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend, backendError } from './testing';
import type { BackupInfo } from '../contract/auth';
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
    ...over,
  };
}

describe('F20 backups', () => {
  it('backup_list returns the history, newest first, unwrapped from the list response', async () => {
    const backend = new FakeBackend().on('backup_list', () => ({
      backups: [backup({ id: 2 }), backup({ id: 1, kind: 'PRE_UPGRADE' })],
    }));
    const list = await bridge(backend).call<unknown, BackupInfo[]>('backup_list', {});
    expect(list.map((b) => b.id)).toEqual([2, 1]);
    expect(list[1]?.kind).toBe('PRE_UPGRADE');
    expect(backend.sent()).toEqual(['backup_list']);
  });

  it('backup_run takes one backup with no arguments and returns it with no warning', async () => {
    const backend = new FakeBackend().on('backup_run', (req) => {
      expect(req).toEqual({});
      return { info: backup({ id: 3 }), warning: null };
    });
    const res = await bridge(backend).call<unknown, BackupRunResult>('backup_run', {});
    expect(res.info.id).toBe(3);
    expect(res.info.verified).toBe(true);
    expect(res.warning).toBeNull();
    expect(backend.count('backup_run')).toBe(1);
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
