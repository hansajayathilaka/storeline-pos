import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { PermissionDef, Role } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Role-permission matrix (S31, F01-FR-004). Space toggles; F5 saves changed roles. */
export class RolesState {
  roles = $state<Role[]>([]);
  catalogue = $state.raw<PermissionDef[]>([]);
  original = $state.raw<Role[]>([]);
  row = $state(0);
  col = $state(0);
  loading = $state(true);
  saving = $state(false);
  error = $state('');

  get dirtyCodes(): string[] {
    return this.roles
      .filter((role) => {
        const before = this.original.find((r) => r.code === role.code);
        if (!before) return true;
        const a = [...role.permissions].sort();
        const b = [...before.permissions].sort();
        return a.length !== b.length || a.some((p, i) => p !== b[i]);
      })
      .map((r) => r.code);
  }

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      const [roles, catalogue] = await Promise.all([
        api.admin.roles(),
        api.admin.permissionCatalogue(),
      ]);
      this.roles = structuredClone(roles);
      this.original = structuredClone(roles);
      this.catalogue = catalogue;
      this.row = Math.min(this.row, Math.max(0, catalogue.length - 1));
      this.col = Math.min(this.col, Math.max(0, roles.length - 1));
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  move(dRow: number, dCol: number): void {
    const rows = this.catalogue.length;
    const cols = this.roles.length;
    if (rows === 0 || cols === 0) return;
    this.row = (this.row + dRow + rows) % rows;
    this.col = (this.col + dCol + cols) % cols;
  }

  setCursor(row: number, col: number): void {
    this.row = Math.max(0, Math.min(this.catalogue.length - 1, row));
    this.col = Math.max(0, Math.min(this.roles.length - 1, col));
  }

  toggle(row = this.row, col = this.col): void {
    const permission = this.catalogue[row];
    const role = this.roles[col];
    if (!permission || !role) return;
    role.permissions = role.permissions.includes(permission.key)
      ? role.permissions.filter((p) => p !== permission.key)
      : [...role.permissions, permission.key];
  }

  async save(): Promise<number> {
    const codes = this.dirtyCodes;
    if (codes.length === 0) {
      this.error = t('cfg.noChanges');
      return 0;
    }
    this.saving = true;
    this.error = '';
    let saved = 0;
    try {
      for (const code of codes) {
        const role = this.roles.find((r) => r.code === code);
        if (!role) continue;
        const updated = await api.admin.updateRole({
          code: role.code,
          name: role.name,
          permissions: [...role.permissions],
          allows_pin: role.allows_pin,
          idle_minutes: role.idle_minutes,
        });
        this.roles = this.roles.map((r) => (r.code === updated.code ? updated : r));
        this.original = this.original.map((r) => (r.code === updated.code ? updated : r));
        saved += 1;
      }
      return saved;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('rol.saveFailed');
      return saved;
    } finally {
      this.saving = false;
    }
  }
}
