import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { RefListEntry, RefListKind, RefUsage } from '../../lib/api/types';
import { t } from '../../lib/i18n';
import { toasts } from '../../lib/shell/toasts.svelte';
import { ui } from '../../lib/shell/ui.svelte';

export function errorText(e: unknown): string {
  return isApiError(e) ? e.message : t('common.loadFailed');
}

export function usageText(usage: RefUsage): string {
  if (usage.total === 0) return t('refdata.unused');
  return usage.by_entity
    .map((e) => `${t(`refdata.usage.${e.entity}`)}: ${e.count}`)
    .join(', ');
}

/** The entries of one list kind, with the changes the maintenance screens make to them. */
export class RefList {
  entries = $state.raw<RefListEntry[]>([]);
  error = $state('');

  constructor(readonly kind: RefListKind) {}

  async load(): Promise<void> {
    try {
      this.entries = await api.refdata.entries({ kind: this.kind });
      this.error = '';
    } catch (e) {
      this.error = errorText(e);
    }
  }

  /** Deactivate (after showing the usage and asking) or reactivate. */
  async toggle(entry: RefListEntry): Promise<void> {
    const key = { kind: entry.kind, id: entry.id };
    await this.change(async () => {
      if (!entry.is_active) {
        await api.refdata.reactivate(key);
        return;
      }
      const usage = await api.refdata.usage(key);
      const yes = await ui.confirm(
        t('refdata.deactivateTitle', { name: entry.name }),
        usageText(usage),
      );
      if (yes) await api.refdata.deactivate(key);
    });
  }

  /** Delete an unused entry. One in use is refused by the backend, with the reason. */
  async remove(entry: RefListEntry): Promise<void> {
    const key = { kind: entry.kind, id: entry.id };
    await this.change(async () => {
      const usage = await api.refdata.usage(key);
      const yes = await ui.confirm(
        t('refdata.deleteTitle', { name: entry.name }),
        usageText(usage),
      );
      if (yes) await api.refdata.delete(key);
    });
  }

  async merge(source: RefListEntry, target: RefListEntry): Promise<void> {
    await this.change(async () => {
      const usage = await api.refdata.usage({ kind: source.kind, id: source.id });
      const yes = await ui.confirm(
        t('refdata.mergeTitle', { name: source.name, target: target.name }),
        usageText(usage),
      );
      if (!yes) return;
      await api.refdata.merge({ kind: source.kind, source_id: source.id, target_id: target.id });
      toasts.show(t('refdata.merged', { name: source.name, target: target.name }), 'success');
    });
  }

  private async change(run: () => Promise<void>): Promise<void> {
    try {
      await run();
      await this.load();
    } catch (e) {
      toasts.show(errorText(e), 'warning');
    }
  }
}
