import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  BackupInfo,
  BackupListView,
  BackupManifestView,
  BackupRestoreResponse,
  BackupSettings,
  BackupSettingsUpdateRequest,
  BackupTestRestoreResponse,
  IntegrityRunResponse,
  MaintenanceRunResponse,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** The message of a failed call, or `fallback` when the failure is not an API error. */
export function errorText(e: unknown, fallback: string): string {
  return isApiError(e) ? e.message : fallback;
}

/** Validation messages by field (`details.errors`), for the settings form. */
export function fieldErrors(e: unknown): Record<string, string> {
  const errors = (e as { details?: { errors?: { field: string; message: string }[] } }).details
    ?.errors;
  const out: Record<string, string> = {};
  for (const err of errors ?? []) out[err.field] = err.message;
  return out;
}

/** The dialogs on the backup screen (one at a time). */
export type BackupDialog = 'none' | 'settings' | 'restore' | 'integrity' | 'maintenance';

/** The restore wizard: 1 manifest and test, 2 safety note, 3 confirm, 4 requested. */
export type RestoreStep = 1 | 2 | 3 | 4;

/** F20 backups screen state: the history, backup runs, settings, restore, integrity and maintenance. */
export class BackupState {
  view = $state.raw<BackupListView | null>(null);
  loading = $state(false);
  error = $state('');
  /** Warnings from the last backup run (for example a missing extra folder). */
  warnings = $state<string[]>([]);
  running = $state(false);
  progress = $state(0);
  cursor = $state(0);
  dialog = $state<BackupDialog>('none');

  settings = $state.raw<BackupSettings | null>(null);
  settingsErrors = $state<Record<string, string>>({});
  settingsError = $state('');

  manifest = $state.raw<BackupManifestView | null>(null);
  manifestError = $state('');
  testResult = $state.raw<BackupTestRestoreResponse | null>(null);
  testError = $state('');
  testBusy = $state(false);
  restoreStep = $state<RestoreStep>(1);
  restoreResult = $state.raw<BackupRestoreResponse | null>(null);
  restoreError = $state('');
  restoreBusy = $state(false);

  integrity = $state.raw<IntegrityRunResponse | null>(null);
  integrityError = $state('');
  maintenance = $state.raw<MaintenanceRunResponse | null>(null);
  maintenanceError = $state('');
  maintenanceBusy = $state(false);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.cursor = this.cursor;
  }

  /** The history, newest first. */
  get rows(): BackupInfo[] {
    return (this.view?.backups ?? []).slice().sort((a, b) => b.id - a.id);
  }

  get restorePending(): boolean {
    return this.view?.restore_pending ?? false;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.view = await api.admin.backups();
      this.cursor = Math.min(this.cursor, Math.max(0, this.rows.length - 1));
      this.persist();
    } catch (e) {
      this.error = errorText(e, t('common.loadFailed'));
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

  /** Fake progress, then the real backup command (F20-FR-005). Returns false when one is running. */
  async backupNow(): Promise<boolean> {
    if (this.running) return false;
    this.running = true;
    this.progress = 0;
    this.warnings = [];
    const timer = setInterval(() => {
      this.progress = Math.min(90, this.progress + 15);
    }, 90);
    try {
      await new Promise((resolve) => setTimeout(resolve, 650));
      const result = await api.admin.runBackup();
      this.progress = 100;
      this.warnings = result.warnings;
      await this.run();
      return true;
    } catch (e) {
      this.error = errorText(e, t('backup.failed'));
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
      this.error = errorText(e, t('backup.verifyFailed'));
      return false;
    }
  }

  async loadSettings(): Promise<void> {
    this.settingsError = '';
    try {
      this.settings = await api.admin.backupSettings();
    } catch (e) {
      this.settingsError = errorText(e, t('common.loadFailed'));
    }
  }

  /** Save the settings. On a validation error the field messages are kept for the form. */
  async saveSettings(req: BackupSettingsUpdateRequest): Promise<boolean> {
    this.settingsErrors = {};
    this.settingsError = '';
    try {
      this.settings = await api.admin.updateBackupSettings(req);
      return true;
    } catch (e) {
      this.settingsErrors = fieldErrors(e);
      this.settingsError = errorText(e, t('backup.settingsFailed'));
      return false;
    }
  }

  async loadManifest(id: number): Promise<void> {
    this.manifest = null;
    this.manifestError = '';
    try {
      this.manifest = await api.admin.backupManifest({ id });
    } catch (e) {
      this.manifestError = errorText(e, t('common.loadFailed'));
    }
  }

  /** Test restore (F20-FR-006): opens the copy read only; nothing changes. */
  async testRestore(id: number): Promise<boolean> {
    if (this.testBusy) return false;
    this.testBusy = true;
    this.testError = '';
    try {
      this.testResult = await api.admin.testRestore({ id });
      return true;
    } catch (e) {
      this.testError = errorText(e, t('backup.testRestoreFailed'));
      return false;
    } finally {
      this.testBusy = false;
    }
  }

  /** The restore request (F20-FR-006): a safety copy is taken; the restore starts at restart. */
  async restore(id: number): Promise<boolean> {
    if (this.restoreBusy) return false;
    this.restoreBusy = true;
    this.restoreError = '';
    try {
      this.restoreResult = await api.admin.restoreBackup({ id });
      this.restoreStep = 4;
      await this.run();
      return true;
    } catch (e) {
      this.restoreError = errorText(e, t('backup.restoreFailed'));
      return false;
    } finally {
      this.restoreBusy = false;
    }
  }

  /** Opens the restore wizard at step 1 (the dialog loads the manifest and runs the test restore). */
  openRestore(): void {
    this.restoreStep = 1;
    this.testBusy = false;
    this.restoreResult = null;
    this.restoreError = '';
    this.manifest = null;
    this.manifestError = '';
    this.testResult = null;
    this.testError = '';
    this.dialog = 'restore';
  }

  /** Opens the settings form once the current values are loaded. */
  async openSettings(): Promise<void> {
    this.settingsErrors = {};
    await this.loadSettings();
    if (this.settings) this.dialog = 'settings';
  }

  /** Opens the integrity report and runs it (read only). */
  async openIntegrity(): Promise<void> {
    this.integrity = null;
    this.dialog = 'integrity';
    await this.runIntegrity();
  }

  openMaintenance(): void {
    this.maintenance = null;
    this.maintenanceError = '';
    this.dialog = 'maintenance';
  }

  closeDialog(): void {
    this.dialog = 'none';
  }

  /** Moves the restore wizard on: step 1 needs a passing test restore, then the safety note, then the confirm step. */
  nextRestoreStep(): void {
    if (this.restoreStep === 1 && this.testResult?.ok && !this.testBusy) this.restoreStep = 2;
    else if (this.restoreStep === 2) this.restoreStep = 3;
  }

  async runIntegrity(): Promise<void> {
    this.integrityError = '';
    try {
      this.integrity = await api.admin.integrityCheck();
    } catch (e) {
      this.integrityError = errorText(e, t('common.loadFailed'));
    }
  }

  async runMaintenance(): Promise<void> {
    if (this.maintenanceBusy) return;
    this.maintenanceBusy = true;
    this.maintenanceError = '';
    try {
      this.maintenance = await api.admin.maintenance();
    } catch (e) {
      this.maintenanceError = errorText(e, t('backup.maintenanceFailed'));
    } finally {
      this.maintenanceBusy = false;
    }
  }
}
