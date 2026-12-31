import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { SettingDef, SettingValue } from '../../lib/api/types';
import { t } from '../../lib/i18n';
import { session } from '../../lib/session/session.svelte';

/** The tab of this device's own preferences. They are not catalogue settings: no save, no audit. */
export const GENERAL = 'general';

/** Settings catalogue state (S28, F02-FR-003). Typed editors write only changed keys. */
export class SettingsState {
  draft = $state<SettingDef[]>([]);
  lists = $state<Record<string, string>>({});
  dirty = $state<Record<string, boolean>>({});
  activeModule = $state(GENERAL);
  loading = $state(true);
  saving = $state(false);
  error = $state('');

  get modules(): string[] {
    return [GENERAL, ...new Set(this.draft.map((s) => s.module))];
  }

  get visible(): SettingDef[] {
    return this.draft.filter((s) => s.module === this.activeModule);
  }

  get dirtyKeys(): string[] {
    return Object.keys(this.dirty).filter((k) => this.dirty[k]);
  }

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      const all = await api.admin.settings();
      this.draft = structuredClone(all);
      this.resetEditing();
      if (!this.modules.includes(this.activeModule)) {
        this.activeModule = GENERAL;
      }
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  private resetEditing(): void {
    this.dirty = {};
    const lists: Record<string, string> = {};
    for (const s of this.draft) {
      if (s.type === 'int_list' && Array.isArray(s.value)) lists[s.key] = s.value.join(', ');
    }
    this.lists = lists;
  }

  setModule(module: string): void {
    this.activeModule = module;
  }

  setValue(key: string, value: SettingDef['value']): void {
    const setting = this.draft.find((s) => s.key === key);
    if (!setting) return;
    setting.value = value;
    this.dirty = { ...this.dirty, [key]: true };
  }

  setList(key: string, text: string): void {
    this.lists = { ...this.lists, [key]: text };
    this.dirty = { ...this.dirty, [key]: true };
  }

  private valuesToSave(): SettingValue[] | null {
    const values: SettingValue[] = [];
    for (const key of this.dirtyKeys) {
      const setting = this.draft.find((s) => s.key === key);
      if (!setting) continue;
      if (setting.type === 'int_list') {
        const parts = (this.lists[key] ?? '')
          .split(',')
          .map((p) => p.trim())
          .filter((p) => p !== '');
        if (parts.some((p) => !/^\d+$/.test(p))) {
          this.error = t('cfg.invalidList');
          return null;
        }
        values.push({ key, value: parts.map((p) => Number(p)) });
      } else {
        values.push({ key, value: setting.value });
      }
    }
    return values;
  }

  async save(): Promise<boolean> {
    const values = this.valuesToSave();
    if (values === null) return false;
    if (values.length === 0) {
      this.error = t('cfg.noChanges');
      return false;
    }
    this.saving = true;
    this.error = '';
    try {
      this.draft = await api.admin.updateSettings({ values });
      session.applySettings(values);
      this.resetEditing();
      if (!this.modules.includes(this.activeModule)) {
        this.activeModule = GENERAL;
      }
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('cfg.saveFailed');
      return false;
    } finally {
      this.saving = false;
    }
  }
}
