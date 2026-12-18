// The prototype backend's first run (F01-AC-001, F01-FR-001): the status check and the Owner
// creation follow the backend rules, so a demo build behaves like the real app on an empty database.
import { describe, expect, it } from 'vitest';
import { buildSeed, type DbState } from '../db';
import { authHandlers } from './auth';
import type { Ctx } from './context';
import { ApiFault } from '../../transport';

function ctxFor(db: DbState): Ctx {
  return { db, user: null, permissions: [], token: null, now: () => 1_000_000 };
}

function handlers() {
  const { app_status, auth_setup_owner } = authHandlers;
  if (!app_status || !auth_setup_owner) throw new Error('first-run handlers are missing');
  return { app_status, auth_setup_owner };
}

function withoutOwner(): DbState {
  const db = buildSeed('2026-12-12');
  db.users = db.users.filter((u) => u.role_code !== 'OWNER');
  return db;
}

const form = { code: 'boss', full_name: ' Nadee Perera ', password: 'secret1', pin: '2468' };

describe('mock first run (F01-AC-001, F01-FR-001)', () => {
  it('f01_ac_001_status_is_false_while_the_seeded_owner_exists', () => {
    const { app_status } = handlers();
    expect(app_status(ctxFor(buildSeed('2026-12-12')), {}).setup_required).toBe(false);
  });

  it('f01_ac_001_status_is_true_on_an_empty_database', () => {
    const { app_status } = handlers();
    expect(app_status(ctxFor(withoutOwner()), {}).setup_required).toBe(true);
  });

  it('f01_fr_001_setup_creates_the_owner_and_returns_a_recovery_code_and_session', () => {
    const { app_status, auth_setup_owner } = handlers();
    const db = withoutOwner();
    const res = auth_setup_owner(ctxFor(db), form);

    expect(res.recovery_code).toMatch(/^[A-Z0-9]{4}(-[A-Z0-9]{4}){3}$/);
    expect(res.session.user).toMatchObject({
      code: 'BOSS',
      full_name: 'Nadee Perera',
      roles: ['OWNER'],
    });
    expect(res.session.token).toBeTruthy();
    expect(res.session.idle_minutes).toBeGreaterThan(0);
    expect(app_status(ctxFor(db), {}).setup_required).toBe(false);
  });

  it('f01_fr_001_a_second_setup_is_refused_with_a_conflict', () => {
    const { auth_setup_owner } = handlers();
    const db = withoutOwner();
    auth_setup_owner(ctxFor(db), form);
    let refused: ApiFault | undefined;
    try {
      auth_setup_owner(ctxFor(db), { ...form, code: 'OTHER' });
    } catch (e) {
      refused = e as ApiFault;
    }
    expect(refused).toBeInstanceOf(ApiFault);
    expect(refused?.code).toBe('CONFLICT');
  });

  it('f01_fr_001_setup_reports_every_bad_field_like_the_backend', () => {
    const { auth_setup_owner } = handlers();
    try {
      auth_setup_owner(ctxFor(withoutOwner()), {
        code: 'BOSS',
        full_name: ' ',
        password: '123',
        pin: 'BOSS',
      });
      throw new Error('expected a validation error');
    } catch (e) {
      const fault = e as ApiFault;
      expect(fault.code).toBe('VALIDATION');
      const errors = (fault.details as { errors: { field: string; code: string }[] }).errors;
      expect(errors.map((x) => [x.field, x.code])).toEqual([
        ['password', 'PASSWORD_TOO_SHORT'],
        ['pin', 'PIN_NOT_NUMERIC'],
        ['full_name', 'REQUIRED'],
      ]);
    }
  });
});
