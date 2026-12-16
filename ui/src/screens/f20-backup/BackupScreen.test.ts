// F20 backup screen: what each signed-in user sees, the Owner-only restore wizard (manifest and test restore
// first, then the safety note, then the confirm step) and the settings validation messages from the service.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import BackupScreen from './BackupScreen.svelte';
import { hasPermission } from '../../lib/session/permissions';

const { api, perms } = vi.hoisted(() => ({
  api: {
    admin: {
      backups: vi.fn(),
      runBackup: vi.fn(),
      verifyBackup: vi.fn(),
      backupManifest: vi.fn(),
      testRestore: vi.fn(),
      restoreBackup: vi.fn(),
      backupSettings: vi.fn(),
      updateBackupSettings: vi.fn(),
      integrityCheck: vi.fn(),
      maintenance: vi.fn(),
    },
  },
  perms: { granted: [] as string[] },
}));

vi.mock('../../lib/api/client', () => ({ api }));
vi.mock('../../lib/session/session.svelte', () => ({
  session: {
    can: (required?: string | readonly string[]) =>
      required === undefined ||
      (typeof required === 'string'
        ? hasPermission(perms.granted, required)
        : required.some((r) => hasPermission(perms.granted, r))),
  },
}));

const OWNER = ['settings.*', 'backup.run', 'backup.restore', 'integrity.run', 'maintenance.run'];
const CASHIER = ['backup.run'];

function backup(id: number, over: Record<string, unknown> = {}) {
  return {
    id,
    finished_at: '2026-12-15T04:30:00.000Z',
    ok: true,
    size_bytes: 4_000_000,
    kind: 'AUTO',
    file_name: `shop_20261215_${id}.bmbak`,
    sha256: 'ab12',
    verified: true,
    error: null,
    targets: ['C:\\Storeline\\Backups'],
    pruned: false,
    ...over,
  };
}

function view(restorePending = false) {
  return {
    backups: [backup(1), backup(2, { kind: 'MANUAL' })],
    primary_folder: 'C:\\Storeline\\Backups',
    restore_pending: restorePending,
  };
}

const manifest = {
  id: 2,
  file_name: 'shop_20261215_2.bmbak',
  created_at: '2026-12-15T04:30:00.000Z',
  app_version: '0.1.0',
  schema_version: 32,
  sha256: 'ab12',
  size_bytes: 4_000_000,
  integrity_check: 'ok',
  row_counts: [{ table: 'items', count: 1240 }],
};

const testOk = {
  id: 2,
  ok: true,
  problems: [],
  row_count_mismatches: [],
  row_counts: [{ table: 'items', count: 1240 }],
  checked_at: '2026-12-15T05:00:00.000Z',
};

const tab = (): never => ({ id: 't1', state: {} }) as never;

beforeEach(() => {
  for (const fn of Object.values(api.admin)) fn.mockReset();
  api.admin.backups.mockResolvedValue(view());
  api.admin.backupManifest.mockResolvedValue(manifest);
  api.admin.testRestore.mockResolvedValue(testOk);
  api.admin.backupSettings.mockResolvedValue({
    auto_time: '13:00',
    primary_folder: 'C:\\Storeline\\Backups',
    extra_folders: ['', ''],
    keep_daily: 7,
    keep_weekly: 4,
    keep_monthly: 12,
  });
});

describe('BackupScreen', () => {
  it('a cashier can back up but sees no restore, settings, integrity or maintenance controls', async () => {
    perms.granted = CASHIER;
    render(BackupScreen, { tab: tab() });
    await waitFor(() => expect(screen.getByText('shop_20261215_1.bmbak')).toBeInTheDocument());

    expect(screen.getByRole('button', { name: /Back up now/ })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Restore from backup/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Test restore/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Backup settings/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Integrity check/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Maintenance/ })).toBeNull();
    expect(screen.getByText('Only the Owner can test or restore a backup.')).toBeInTheDocument();
  });

  it('the Owner tests the copy, then walks through the safety note to the confirm step', async () => {
    perms.granted = OWNER;
    api.admin.restoreBackup.mockResolvedValue({
      restart_required: true,
      backup: backup(2),
      safety: backup(3, { kind: 'SAFETY', file_name: 'shop_safety_3.bmbak' }),
      message: 'Restart Storeline to apply the restore.',
    });
    render(BackupScreen, { tab: tab() });
    await waitFor(() => expect(screen.getByText('shop_20261215_2.bmbak')).toBeInTheDocument());

    await fireEvent.click(screen.getByRole('button', { name: /Restore from backup/ }));
    await waitFor(() => expect(api.admin.testRestore).toHaveBeenCalledWith({ id: 2 }));
    await waitFor(() =>
      expect(
        screen.getByText('Test restore passed. The copy opens and matches its manifest.'),
      ).toBeInTheDocument(),
    );
    expect(api.admin.backupManifest).toHaveBeenCalledWith({ id: 2 });

    await fireEvent.click(screen.getByRole('button', { name: /Next/ }));
    expect(screen.getByText('A safety backup is taken first.')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: /Next/ }));
    expect(screen.getByText('Restore shop_20261215_2.bmbak?')).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('button', { name: /Yes/ }));
    await waitFor(() => expect(api.admin.restoreBackup).toHaveBeenCalledWith({ id: 2 }));
    await waitFor(() =>
      expect(screen.getByText('Restart Storeline to apply the restore.')).toBeInTheDocument(),
    );
  });

  it('a failed test restore blocks the wizard and shows what was wrong', async () => {
    perms.granted = OWNER;
    api.admin.testRestore.mockResolvedValue({
      ...testOk,
      ok: false,
      problems: ['integrity check: row 4 out of order'],
    });
    render(BackupScreen, { tab: tab() });
    await waitFor(() => expect(screen.getByText('shop_20261215_2.bmbak')).toBeInTheDocument());

    await fireEvent.click(screen.getByRole('button', { name: /Restore from backup/ }));
    await waitFor(() =>
      expect(screen.getByText('integrity check: row 4 out of order')).toBeInTheDocument(),
    );
    expect(screen.getByRole('button', { name: /Next/ })).toBeDisabled();
  });

  it('a restore waiting for restart shows the banner and blocks backups', async () => {
    perms.granted = OWNER;
    api.admin.backups.mockResolvedValue(view(true));
    render(BackupScreen, { tab: tab() });
    await waitFor(() =>
      expect(
        screen.getByText(
          'A restore is waiting. Restart Storeline to apply it. Changes are blocked until then.',
        ),
      ).toBeInTheDocument(),
    );
    expect(screen.getByRole('button', { name: /Back up now/ })).toBeDisabled();
  });

  it('settings show the field message the service returns for a bad backup time', async () => {
    perms.granted = OWNER;
    api.admin.updateBackupSettings.mockRejectedValue({
      code: 'VALIDATION',
      message: 'Some settings are not valid.',
      details: {
        errors: [{ field: 'auto_time', code: 'INVALID_TIME', message: 'Use HH:MM', line_no: null }],
      },
    });
    render(BackupScreen, { tab: tab() });
    await waitFor(() => expect(screen.getByText('shop_20261215_1.bmbak')).toBeInTheDocument());

    await fireEvent.click(screen.getByRole('button', { name: /Backup settings/ }));
    await waitFor(() => expect(screen.getByLabelText(/Daily backup time/)).toBeInTheDocument());
    await fireEvent.input(screen.getByLabelText(/Daily backup time/), {
      target: { value: '25:00' },
    });
    await fireEvent.click(screen.getByRole('button', { name: /Save/ }));
    await waitFor(() => expect(screen.getByText('Use HH:MM')).toBeInTheDocument());
  });
});
