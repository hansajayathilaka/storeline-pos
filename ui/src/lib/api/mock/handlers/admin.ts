import type { AuditEntry, CompanyProfile, SettingDef, User } from '../../types';
import { buildPermissionCatalogue } from '../seed/roles';
import type { DbState, StoredUser } from '../db';
import { fail, requirePermission, requireSession, type Ctx, type HandlerTable } from './context';

function toUser(u: StoredUser): User {
  return {
    id: u.id,
    code: u.code,
    full_name: u.full_name,
    role_codes: [u.role_code],
    is_active: u.is_active,
    last_login_at: u.last_login_at,
  };
}

function nextUserId(db: DbState): number {
  return db.users.reduce((a, u) => Math.max(a, u.id), 0) + 1;
}

/** F21: every settings/user/role change writes one audit row (F02-FR-006, F01-FR-003). */
function audit(ctx: Ctx, action: string, entity: string, detail: string): void {
  const user = ctx.user;
  if (!user) return;
  const entry: AuditEntry = {
    id: ctx.db.audit_log.reduce((a, e) => Math.max(a, e.id), 0) + 1,
    at: new Date(ctx.now()).toISOString(),
    user_code: user.code,
    action,
    entity,
    detail,
  };
  ctx.db.audit_log.push(entry);
}

function visibleSettings(ctx: Ctx): SettingDef[] {
  const owner = ctx.user?.role_code === 'OWNER';
  return structuredClone(ctx.db.settings.filter((s) => owner || !s.owner_only));
}

function assertOwnerRemains(
  db: DbState,
  userId: number,
  nextActive: boolean,
  nextRole: string,
): void {
  const owners = db.users.filter((u) => u.is_active && u.role_code === 'OWNER');
  if (!owners.some((u) => u.id === userId)) return;
  const remaining = owners.filter((u) => u.id !== userId || (nextActive && nextRole === 'OWNER'));
  if (remaining.length === 0) {
    fail('LAST_OWNER', 'At least one active user must keep the Owner role (F01-BR-003).');
  }
}

function assertPin(secret: string, code: string): void {
  if (!/^\d{4,6}$/.test(secret)) {
    fail('VALIDATION', 'The PIN must be 4–6 digits.', { field: 'secret' });
  }
  if (secret === code) {
    fail('VALIDATION', 'The PIN cannot equal the user code.', { field: 'secret' });
  }
}

function assertCode(code: string): void {
  if (!/^[A-Z0-9-]{2,20}$/.test(code)) {
    fail('VALIDATION', 'Use 2–20 letters, digits or hyphens for the user code.', { field: 'code' });
  }
}

function assertRole(db: DbState, code: string): void {
  if (!db.roles.some((r) => r.code === code)) {
    fail('VALIDATION', 'Choose a role for the user.', { field: 'role_codes' });
  }
}

function validateSettingValue(s: SettingDef, value: SettingDef['value']): void {
  const bad = (message: string): never => fail('VALIDATION', message, { field: s.key });
  switch (s.type) {
    case 'bool':
      if (typeof value !== 'boolean') bad('Choose on or off.');
      break;
    case 'int':
      if (typeof value !== 'number' || !Number.isInteger(value) || value < 0) {
        bad('Enter a whole number of zero or more.');
      }
      break;
    case 'pct':
      if (typeof value !== 'number' || !Number.isInteger(value) || value < 0 || value > 10_000) {
        bad('Enter a percentage between 0 and 100.');
      }
      break;
    case 'enum':
      if (typeof value !== 'string' || !(s.options ?? []).includes(value)) {
        bad('Choose one of the listed values.');
      }
      break;
    case 'text':
      if (typeof value !== 'string') bad('Enter text.');
      if (s.key === 'labels.price_code_key' && !/^[A-Z]{10}$/.test(String(value))) {
        bad('The price code key must be ten capital letters.');
      }
      break;
    case 'int_list': {
      if (
        !Array.isArray(value) ||
        value.some((v) => typeof v !== 'number' || !Number.isInteger(v) || v < 1)
      ) {
        bad('Enter whole numbers separated by commas.');
      }
      const list = value as number[];
      for (let i = 1; i < list.length; i++) {
        if ((list[i] ?? 0) <= (list[i - 1] ?? 0)) bad('The days must be in increasing order.');
      }
      break;
    }
  }
}

export const adminHandlers: HandlerTable = {
  users_list(ctx) {
    requirePermission(ctx, 'users.*');
    return ctx.db.users.map(toUser);
  },

  users_create(ctx, req) {
    requirePermission(ctx, 'users.*');
    const code = req.code.trim().toUpperCase();
    assertCode(code);
    if (ctx.db.users.some((u) => u.code === code)) {
      fail('CONFLICT', 'That user code is already in use.', { field: 'code' });
    }
    const fullName = req.full_name.trim();
    if (fullName === '') fail('VALIDATION', 'Enter the full name.', { field: 'full_name' });
    const role = req.role_codes[0] ?? '';
    assertRole(ctx.db, role);
    assertPin(req.secret, code);
    const user: StoredUser = {
      id: nextUserId(ctx.db),
      code,
      full_name: fullName,
      role_code: role as StoredUser['role_code'],
      secret: req.secret,
      is_active: true,
      last_login_at: null,
    };
    ctx.db.users.push(user);
    audit(ctx, 'CREATE', 'user', `${user.code} (${user.full_name})`);
    return toUser(user);
  },

  users_update(ctx, req) {
    requirePermission(ctx, 'users.*');
    const user = ctx.db.users.find((u) => u.id === req.id);
    if (!user) fail('NOT_FOUND', 'That user no longer exists.');
    const fullName = req.full_name.trim();
    if (fullName === '') fail('VALIDATION', 'Enter the full name.', { field: 'full_name' });
    const role = req.role_codes[0] ?? user.role_code;
    assertRole(ctx.db, role);
    const nextActive = req.is_active ?? user.is_active;
    assertOwnerRemains(ctx.db, user.id, nextActive, role);
    const before = `${user.full_name} / ${user.role_code} / ${user.is_active ? 'active' : 'inactive'}`;
    user.full_name = fullName;
    user.role_code = role as StoredUser['role_code'];
    user.is_active = nextActive;
    audit(ctx, 'UPDATE', 'user', `${user.code}: ${before} → ${fullName} / ${role}`);
    return toUser(user);
  },

  users_deactivate(ctx, req) {
    requirePermission(ctx, 'users.*');
    const user = ctx.db.users.find((u) => u.id === req.id);
    if (!user) fail('NOT_FOUND', 'That user no longer exists.');
    assertOwnerRemains(ctx.db, user.id, false, user.role_code);
    user.is_active = false;
    audit(ctx, 'DEACTIVATE', 'user', user.code);
    return toUser(user);
  },

  users_reset_secret(ctx, req) {
    requirePermission(ctx, 'users.*');
    const user = ctx.db.users.find((u) => u.id === req.id);
    if (!user) fail('NOT_FOUND', 'That user no longer exists.');
    assertPin(req.secret, user.code);
    user.secret = req.secret;
    audit(ctx, 'RESET_SECRET', 'user', user.code);
    return null;
  },

  roles_list(ctx) {
    requirePermission(ctx, 'roles.*');
    return structuredClone(ctx.db.roles);
  },

  roles_update(ctx, req) {
    requirePermission(ctx, 'roles.*');
    const role = ctx.db.roles.find((r) => r.code === req.code);
    if (!role) fail('NOT_FOUND', 'That role no longer exists.');
    const catalogue = new Set(buildPermissionCatalogue().map((p) => p.key));
    for (const permission of req.permissions) {
      if (!catalogue.has(permission)) {
        fail('VALIDATION', `Unknown permission ${permission}.`, { field: 'permissions' });
      }
    }
    const name = req.name?.trim() ?? role.name;
    if (name === '') fail('VALIDATION', 'Enter a role name.', { field: 'name' });
    const before = role.permissions.length;
    role.name = name;
    role.permissions = [...new Set(req.permissions)];
    role.allows_pin = req.allows_pin ?? role.allows_pin;
    role.idle_minutes = req.idle_minutes ?? role.idle_minutes;
    audit(
      ctx,
      'UPDATE',
      'role',
      `${role.code}: ${before} → ${role.permissions.length} permissions`,
    );
    return structuredClone(role);
  },

  permissions_catalogue(ctx) {
    requirePermission(ctx, 'roles.*');
    return buildPermissionCatalogue();
  },

  company_get(ctx) {
    requireSession(ctx);
    return { ...ctx.db.company };
  },

  company_update(ctx, req) {
    requirePermission(ctx, 'settings.*');
    if (req.business_name.trim() === '') {
      fail('VALIDATION', 'Enter the business name.', { field: 'business_name' });
    }
    const before = ctx.db.company.business_name;
    const next: CompanyProfile = {
      business_name: req.business_name.trim(),
      proprietor: req.proprietor.trim(),
      address1: req.address1.trim(),
      address2: req.address2.trim(),
      address3: req.address3.trim(),
      phone1: req.phone1.trim(),
      phone2: req.phone2.trim(),
      email: req.email.trim(),
      registration_no: req.registration_no.trim(),
      tax_registration_no: req.tax_registration_no.trim(),
      tagline: req.tagline.trim(),
      document_footer: req.document_footer.trim(),
    };
    ctx.db.company = next;
    audit(ctx, 'UPDATE', 'company', `${before} → ${next.business_name}`);
    return { ...ctx.db.company };
  },

  settings_get_all(ctx) {
    // F01-AC-002: settings commands return FORBIDDEN for a Cashier.
    requirePermission(ctx, 'settings.*');
    return visibleSettings(ctx);
  },

  settings_update(ctx, req) {
    requirePermission(ctx, 'settings.*');
    const owner = ctx.user?.role_code === 'OWNER';
    const changed: string[] = [];
    for (const entry of req.values) {
      const setting = ctx.db.settings.find((s) => s.key === entry.key);
      if (!setting) fail('NOT_FOUND', `Unknown setting ${entry.key}.`, { field: entry.key });
      if (setting.owner_only && !owner) {
        fail('FORBIDDEN', 'Only the owner can change this setting.', { field: entry.key });
      }
      validateSettingValue(setting, entry.value);
      if (JSON.stringify(setting.value) !== JSON.stringify(entry.value)) {
        const before = JSON.stringify(setting.value);
        setting.value = entry.value;
        changed.push(setting.key);
        audit(
          ctx,
          'UPDATE',
          'setting',
          `${setting.key}: ${before} → ${JSON.stringify(entry.value)}`,
        );
      }
    }
    return visibleSettings(ctx);
  },

  number_series_list(ctx) {
    requirePermission(ctx, 'settings.*');
    return structuredClone(ctx.db.number_series);
  },

  number_series_update(ctx, req) {
    requirePermission(ctx, 'settings.*');
    const series = ctx.db.number_series.find((s) => s.doc_type === req.doc_type);
    if (!series) fail('NOT_FOUND', 'That number series no longer exists.');
    const prefix = req.prefix.trim();
    if (prefix === '') fail('VALIDATION', 'Enter a prefix.', { field: 'prefix' });
    if (!Number.isInteger(req.padding) || req.padding < 1 || req.padding > 10) {
      fail('VALIDATION', 'Padding must be between 1 and 10.', { field: 'padding' });
    }
    // F02-FR-002 / F02-AC-002: a number may never go back below the last one used.
    if (!Number.isInteger(req.next_number) || req.next_number <= series.last_used) {
      fail('VALIDATION', 'The next number must be higher than the last one used.', {
        field: 'next_number',
      });
    }
    const before = `${series.prefix}${series.next_number}/${series.padding}`;
    series.prefix = prefix;
    series.next_number = req.next_number;
    series.padding = req.padding;
    series.yearly_reset = req.yearly_reset;
    series.updated_at = new Date(ctx.now()).toISOString();
    audit(
      ctx,
      'UPDATE',
      'number_series',
      `${series.doc_type}: ${before} → ${series.prefix}${series.next_number}/${series.padding}`,
    );
    return structuredClone(series);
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
