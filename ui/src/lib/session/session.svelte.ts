import { api } from '../api/client';
import { isApiError } from '../api/transport';
import type { Session, SetupOwnerRequest } from '../api/types';
import { hasAnyPermission } from './permissions';

const KEY = 'storeline-proto:session';

interface Saved {
  token: string;
  locked: boolean;
}

/** The Owner created on first run. Its session stays here until the owner acknowledges the recovery code. */
export interface PendingSetup {
  recoveryCode: string;
  session: Session;
}

/** Session, permission and settings store (architecture §5). The backend still enforces every permission. */
class SessionStore {
  current = $state.raw<Session | null>(null);
  locked = $state(false);
  /** F01-AC-001: `true` while the database has no Owner. `null` until the first-run check has answered. */
  setupRequired = $state<boolean | null>(null);
  pendingSetup = $state.raw<PendingSetup | null>(null);
  /** Last signed-in user code, to pre-fill the login form. */
  lastUserCode = $state(localStorage.getItem('storeline-proto:last-user') ?? '');

  get user(): Session['user'] | null {
    return this.current?.user ?? null;
  }
  get permissions(): readonly string[] {
    return this.current?.permissions ?? [];
  }
  get businessDate(): string {
    return this.current?.business_date ?? '';
  }
  get roleCode(): string {
    return this.current?.user.roles[0] ?? '';
  }
  get settings(): Record<string, unknown> {
    return this.current?.settings ?? {};
  }

  /** True when no permission is required or at least one of the keys is granted. */
  can(required?: string | readonly string[]): boolean {
    if (required === undefined) return true;
    return hasAnyPermission(this.permissions, typeof required === 'string' ? [required] : required);
  }

  setting<T>(key: string, fallback: T): T {
    const v = this.settings[key];
    return v === undefined ? fallback : (v as T);
  }

  /** Settings just saved take effect at once, without a new sign-in. */
  applySettings(values: readonly { key: string; value: unknown }[]): void {
    const saved = (s: Session): Session => {
      const settings = { ...s.settings };
      for (const v of values) settings[v.key] = v.value;
      return { ...s, settings };
    };
    if (this.current) this.current = saved(this.current);
    else if (this.pendingSetup) {
      this.pendingSetup = { ...this.pendingSetup, session: saved(this.pendingSetup.session) };
    }
  }

  private adopt(s: Session): void {
    this.current = s;
    this.locked = false;
    api.setToken(s.token);
    this.lastUserCode = s.user.code;
    localStorage.setItem('storeline-proto:last-user', s.user.code);
    this.save();
  }

  private save(): void {
    if (!this.current) {
      localStorage.removeItem(KEY);
      return;
    }
    const saved: Saved = { token: this.current.token, locked: this.locked };
    localStorage.setItem(KEY, JSON.stringify(saved));
  }

  /** Throws the backend ApiError (AUTH_INVALID / AUTH_LOCKED) for the login form to show. */
  async login(userCode: string, secret: string): Promise<void> {
    try {
      this.adopt(await api.auth.login({ user_code: userCode, secret }));
    } catch (e) {
      // A refused sign-in may mean there is no Owner yet (a database that was never set up):
      // re-check, so the login screen switches to the Owner set-up form.
      await this.checkSetup();
      throw e;
    }
  }

  /** F01-AC-001: asks the backend whether first-run set-up is still needed. Never throws. */
  async checkSetup(): Promise<void> {
    try {
      this.setupRequired = (await api.auth.status()).setup_required;
    } catch {
      this.setupRequired = null;
    }
  }

  /**
   * F01-FR-001: creates the first Owner. The session is held back until `completeSetup`, so the
   * one-time recovery code is shown before the dashboard opens. Throws the backend ApiError.
   */
  async setupOwner(req: SetupOwnerRequest): Promise<void> {
    const res = await api.auth.setupOwner(req);
    this.pendingSetup = { recoveryCode: res.recovery_code, session: res.session };
  }

  /** The owner has the recovery code: the Owner's session becomes the current one. */
  completeSetup(): void {
    const pending = this.pendingSetup;
    if (!pending) return;
    this.pendingSetup = null;
    this.setupRequired = false;
    this.adopt(pending.session);
  }

  /** Reload support: restores the saved token (and lock state) if the mock still knows it. */
  async restore(): Promise<boolean> {
    try {
      const raw = localStorage.getItem(KEY);
      if (!raw) return false;
      const saved = JSON.parse(raw) as Saved;
      api.setToken(saved.token);
      const s = await api.auth.restoreSession();
      this.current = { ...s, token: saved.token };
      this.locked = saved.locked;
      return true;
    } catch (e) {
      api.setToken(null);
      localStorage.removeItem(KEY);
      if (!isApiError(e)) throw e;
      return false;
    }
  }

  async logout(): Promise<void> {
    try {
      await api.auth.logout();
    } finally {
      api.setToken(null);
      this.current = null;
      this.locked = false;
      this.save();
    }
  }

  lock(): void {
    if (!this.current) return;
    this.locked = true;
    this.save();
  }

  /** Unlock with the secret of the user who locked (F01-FR-006). */
  async unlock(secret: string): Promise<void> {
    const u = this.user;
    if (!u) return;
    this.adopt(await api.auth.login({ user_code: u.code, secret }));
  }

  /**
   * Quick switch: sign in as another user from the lock screen. The previous session is closed.
   * A token-holding client (mock, HTTP) ends the previous session itself, with its old token.
   * The Tauri shell already did that in Rust when the login succeeded (it replaces the stored
   * token), so calling logout here would end the new session. Hence the check.
   */
  async switchUser(userCode: string, secret: string): Promise<void> {
    const previous = this.current;
    const next = await api.auth.login({ user_code: userCode, secret });
    if (previous && api.holdsSessionToken()) {
      api.setToken(previous.token);
      await api.auth.logout().catch(() => undefined);
    }
    this.adopt(next);
  }
}

export const session = new SessionStore();
