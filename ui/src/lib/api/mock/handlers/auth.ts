import { hasPermission } from '../../../session/permissions';
import type { Session } from '../../types';
import { demoUsers } from '../seed/users';
import type { DbState, StoredUser } from '../db';
import { fail, requireSession, type HandlerTable } from './context';

const MAX_ATTEMPTS = 5;
const LOCK_MS = 5 * 60_000;

export function permissionsOf(db: DbState, user: StoredUser): string[] {
  return db.roles.find((r) => r.code === user.role_code)?.permissions ?? [];
}

/** Non-secret settings only (PA-10). */
function publicSettings(db: DbState): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const s of db.settings) if (!s.owner_only) out[s.key] = s.value;
  return out;
}

export function buildSession(db: DbState, user: StoredUser, token: string): Session {
  return {
    token,
    user: { id: user.id, code: user.code, full_name: user.full_name, roles: [user.role_code] },
    permissions: permissionsOf(db, user),
    business_date: db.anchor_date,
    settings: publicSettings(db),
  };
}

let tokenSeq = 0;
function newToken(): string {
  tokenSeq += 1;
  return `proto-${Date.now().toString(36)}-${tokenSeq}-${Math.floor(Math.random() * 1e6).toString(36)}`;
}

const hasOwner = (db: DbState): boolean =>
  db.users.some((u) => u.is_active && u.role_code === 'OWNER');

/**
 * Same rules as the backend (F01-FR-001, F01-BR-002): password 6+ characters, PIN 4–6 digits, not the
 * code. The backend stops at the first bad field; the prototype lists every bad field at once.
 */
function firstRunFieldErrors(code: string, password: string, pin: string) {
  const errors: { field: string; code: string; message: string }[] = [];
  if (!/^[A-Z0-9-]{2,20}$/.test(code)) {
    errors.push({
      field: 'code',
      code: 'INVALID_CODE',
      message: 'Use 2–20 letters, digits or hyphens for the user code.',
    });
  }
  if (password.length < 6) {
    errors.push({
      field: 'password',
      code: 'PASSWORD_TOO_SHORT',
      message: 'The password must be at least 6 characters.',
    });
  }
  if (pin.length < 4 || pin.length > 6) {
    errors.push({ field: 'pin', code: 'PIN_LENGTH', message: 'The PIN must be 4–6 digits.' });
  } else if (!/^\d+$/.test(pin)) {
    errors.push({
      field: 'pin',
      code: 'PIN_NOT_NUMERIC',
      message: 'The PIN must use digits only.',
    });
  } else if (pin === code) {
    errors.push({
      field: 'pin',
      code: 'PIN_EQUALS_CODE',
      message: 'The PIN cannot be the same as the user code.',
    });
  }
  return errors;
}

export const authHandlers: HandlerTable = {
  app_status(ctx) {
    return { setup_required: !hasOwner(ctx.db), app_version: 'prototype', schema_version: 0 };
  },

  auth_setup_owner(ctx, req) {
    if (hasOwner(ctx.db)) fail('CONFLICT', 'The Owner account already exists');
    const code = req.code.trim().toUpperCase();
    const errors = firstRunFieldErrors(code, req.password, req.pin);
    const fullName = req.full_name.trim();
    if (fullName === '')
      errors.push({ field: 'full_name', code: 'REQUIRED', message: 'Name is required' });
    if (errors.length > 0)
      fail('VALIDATION', errors[0]?.message ?? 'Check the fields.', { errors });
    if (ctx.db.users.some((u) => u.code === code))
      fail('CONFLICT', `User code ${code} is already used`);
    // The prototype keeps one secret per user: the PIN (the demo accounts sign in with a PIN too).
    const id = ctx.db.users.reduce((a, u) => Math.max(a, u.id), 0) + 1;
    const user: StoredUser = {
      id,
      code,
      full_name: fullName,
      role_code: 'OWNER',
      secret: req.pin,
      is_active: true,
      last_login_at: new Date(ctx.now()).toISOString(),
    };
    ctx.db.users.push(user);
    const token = newToken();
    ctx.db.sessions.push({ token, user_id: user.id, created_at: user.last_login_at ?? '' });
    const groups = Array.from({ length: 4 }, () =>
      Math.random().toString(36).slice(2, 6).toUpperCase().padEnd(4, 'X'),
    );
    const idle = ctx.db.roles.find((r) => r.code === 'OWNER')?.idle_minutes ?? 30;
    const session = { ...buildSession(ctx.db, user, token), idle_minutes: idle };
    return { recovery_code: groups.join('-'), session };
  },

  auth_login(ctx, req) {
    const code = req.user_code.trim().toUpperCase();
    const attempts = ctx.db.login_attempts[code] ?? { count: 0, locked_until: 0 };
    const now = ctx.now();

    // F01-AC-003 (simulated): after 5 wrong secrets even the right one is refused for 5 minutes.
    if (attempts.locked_until > now) {
      const minutes = Math.ceil((attempts.locked_until - now) / 60_000);
      fail(
        'AUTH_LOCKED',
        `Too many wrong attempts. Try again in ${minutes} minute${minutes === 1 ? '' : 's'}.`,
        {
          locked_until: attempts.locked_until,
        },
      );
    }

    const user = ctx.db.users.find((u) => u.code === code && u.is_active);
    if (!user || user.secret !== req.secret) {
      attempts.count += 1;
      if (attempts.count >= MAX_ATTEMPTS) {
        attempts.count = 0;
        attempts.locked_until = now + LOCK_MS;
      }
      ctx.db.login_attempts[code] = attempts;
      fail('AUTH_INVALID', 'User code or password is wrong. Check both and try again.');
    }

    delete ctx.db.login_attempts[code];
    user.last_login_at = new Date(now).toISOString();
    const token = newToken();
    ctx.db.sessions.push({ token, user_id: user.id, created_at: user.last_login_at });
    return buildSession(ctx.db, user, token);
  },

  auth_logout(ctx) {
    ctx.db.sessions = ctx.db.sessions.filter((s) => s.token !== ctx.token);
    return null;
  },

  auth_approve(ctx, req) {
    requireSession(ctx);
    const approver = ctx.db.users.find(
      (u) => u.code === req.approver_code.trim().toUpperCase() && u.is_active,
    );
    if (!approver || approver.secret !== req.secret) {
      fail('AUTH_INVALID', 'Approver code or PIN is wrong.', { field: 'secret' });
    }
    if (!hasPermission(permissionsOf(ctx.db, approver), req.action)) {
      fail('FORBIDDEN', `${approver.full_name} cannot approve this action.`, {
        field: 'approver_code',
      });
    }
    if (req.reason.trim() === '')
      fail('VALIDATION', 'Enter a reason for the approval.', { field: 'reason' });
    // Same rules as the service: give both the entity type and id, or neither;
    // a last-cost approval is always for one item (F01-FR-007).
    const givenType = req.entity_type !== undefined;
    const givenId = req.entity_id !== undefined;
    const boundType = (req.entity_type ?? '').trim();
    if ((givenType || givenId) && (boundType === '' || !givenId)) {
      fail('VALIDATION', 'Give both the entity type and its id, or neither', {
        field: 'entity_id',
      });
    }
    if (req.action === 'items.last_cost.approve' && !givenId) {
      fail('VALIDATION', 'A last-cost approval is for one item', { field: 'entity_id' });
    }
    const token = `appr-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e6).toString(36)}`;
    const expires = new Date(ctx.now() + 2 * 60_000).toISOString();
    ctx.db.approvals.push({
      token,
      action: req.action,
      approver_id: approver.id,
      reason: req.reason.trim(),
      expires_at: expires,
      used: false,
      ...(givenId ? { bound_type: boundType, bound_id: req.entity_id } : {}),
    });
    return { approval_token: token, approver_name: approver.full_name, expires_at: expires };
  },

  proto_demo_users: () => demoUsers(),

  proto_session_get(ctx) {
    const user = requireSession(ctx);
    return buildSession(ctx.db, user, ctx.token ?? '');
  },
};
