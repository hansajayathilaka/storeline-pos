import type { BackupInfo, BackupRunResult } from '../../types';
import { fail, requirePermission, type HandlerTable } from './context';

function fakeSha(seed: number): string {
  const part = (seed * 2654435761) >>> 0;
  return `${part.toString(16).padStart(8, '0')}${'9f3c1a7e'.repeat(7)}`;
}

export const backupHandlers: HandlerTable = {
  backup_run(ctx) {
    requirePermission(ctx, 'backup.run', 'backup.restore');
    const now = new Date(ctx.now());
    const stamp = now.toISOString().slice(0, 16).replace(/[-:T]/g, '');
    const id = Math.max(0, ...ctx.db.backups.map((b) => b.id)) + 1;
    const info: BackupInfo = {
      id,
      finished_at: now.toISOString(),
      ok: true,
      size_bytes: 5_100_000 + id * 13_000,
      kind: 'MANUAL',
      file_name: `shop_${stamp}.bmbak`,
      sha256: fakeSha(id),
      verified: true,
      targets: ['C:\\Storeline\\Backups'],
    };
    ctx.db.backups.push(info);
    const result: BackupRunResult = {
      info: structuredClone(info),
      warning: 'The USB target is not connected. The primary backup was saved (F20-AC-004).',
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
};
