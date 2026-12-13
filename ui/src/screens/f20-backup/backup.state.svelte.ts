import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { BackupInfo } from '../../lib/api/types';
import { t } from '../../lib/i18n';

export class BackupState {
  rows = $state.raw<BackupInfo[]>([]);
  loading = $state(false);
  error = $state('');
  warning = $state('');
  running = $state(false);
  progress = $state(0);
  cursor = $state(0);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.cursor = this.cursor;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      const rows = await api.admin.backups();
      this.rows = rows
        .slice()
        .sort((a, b) => b.finished_at.localeCompare(a.finished_at) || b.id - a.id);
      this.cursor = Math.min(this.cursor, Math.max(0, this.rows.length - 1));
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  setCursor(index: number): void {
    if (this.rows.length === 0) return;
    this.cursor = Math.max(0, Math.min(this.rows.length - 1, index));
    this.persist();
  }

  current(): BackupInfo | undefined {
    return this.rows[this.cursor];
  }

  /** Fake progress, then the real mock backup command (plan §2 S45). */
  async backupNow(): Promise<boolean> {
    if (this.running) return false;
    this.running = true;
    this.progress = 0;
    this.warning = '';
    const timer = setInterval(() => {
      this.progress = Math.min(90, this.progress + 15);
    }, 90);
    try {
      await new Promise((resolve) => setTimeout(resolve, 650));
      const result = await api.admin.runBackup();
      this.progress = 100;
      this.warning = result.warning ?? '';
      await this.run();
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('backup.failed');
      return false;
    } finally {
      clearInterval(timer);
      this.running = false;
    }
  }

  async verify(): Promise<boolean> {
    const info = this.current();
    if (!info) return false;
    try {
      await api.admin.verifyBackup({ id: info.id });
      await this.run();
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('backup.verifyFailed');
      return false;
    }
  }
}
