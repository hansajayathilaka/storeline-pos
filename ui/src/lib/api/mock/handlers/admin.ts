import type { User } from '../../types';
import { fail, requirePermission, requireSession, type HandlerTable } from './context';

export const adminHandlers: HandlerTable = {
  users_list(ctx) {
    requirePermission(ctx, 'users.*');
    return ctx.db.users.map<User>((u) => ({
      id: u.id,
      code: u.code,
      full_name: u.full_name,
      role_codes: [u.role_code],
      is_active: u.is_active,
      last_login_at: u.last_login_at,
    }));
  },

  roles_list(ctx) {
    requirePermission(ctx, 'roles.*');
    return structuredClone(ctx.db.roles);
  },

  permissions_catalogue(ctx) {
    requirePermission(ctx, 'roles.*');
    return [];
  },

  company_get(ctx) {
    requireSession(ctx);
    return { ...ctx.db.company };
  },

  settings_get_all(ctx) {
    // F01-AC-002: settings commands return FORBIDDEN for a Cashier.
    requirePermission(ctx, 'settings.*');
    const owner = ctx.user?.role_code === 'OWNER';
    return structuredClone(ctx.db.settings.filter((s) => owner || !s.owner_only));
  },

  number_series_list(ctx) {
    requirePermission(ctx, 'settings.*');
    return structuredClone(ctx.db.number_series);
  },

  printer_profiles_list(ctx) {
    requireSession(ctx);
    return structuredClone(ctx.db.printer_profiles);
  },

  backup_list(ctx) {
    requireSession(ctx);
    return structuredClone(ctx.db.backups);
  },
};

export { fail };
