import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { Role, User, UsersCreateRequest, UsersUpdateRequest } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Users list state (S30, F01-FR-003). Permissions are enforced again by the mock. */
export class UsersState {
  rows = $state.raw<User[]>([]);
  roles = $state.raw<Role[]>([]);
  loading = $state(false);
  busy = $state(false);
  error = $state('');
  cursor = $state(0);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      const [users, roles] = await Promise.all([
        api.admin.users(),
        api.admin.roles().catch(() => [] as Role[]),
      ]);
      this.rows = users;
      this.roles = roles;
      this.cursor = Math.min(this.cursor, Math.max(0, users.length - 1));
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  setCursor(index: number): void {
    if (this.rows.length === 0) return;
    this.cursor = Math.max(0, Math.min(this.rows.length - 1, index));
    this.saved.cursor = this.cursor;
  }

  async create(req: UsersCreateRequest): Promise<User | null> {
    this.busy = true;
    this.error = '';
    try {
      const user = await api.admin.createUser(req);
      this.rows = [...this.rows, user];
      return user;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('usr.failed');
      return null;
    } finally {
      this.busy = false;
    }
  }

  async update(req: UsersUpdateRequest): Promise<User | null> {
    this.busy = true;
    this.error = '';
    try {
      const user = await api.admin.updateUser(req);
      this.rows = this.rows.map((u) => (u.id === user.id ? user : u));
      return user;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('usr.failed');
      return null;
    } finally {
      this.busy = false;
    }
  }

  async deactivate(id: number): Promise<boolean> {
    this.busy = true;
    this.error = '';
    try {
      const user = await api.admin.deactivateUser({ id });
      this.rows = this.rows.map((u) => (u.id === user.id ? user : u));
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('usr.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  async resetSecret(id: number, secret: string): Promise<boolean> {
    this.busy = true;
    this.error = '';
    try {
      await api.admin.resetUserSecret({ id, secret });
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('usr.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }
}
