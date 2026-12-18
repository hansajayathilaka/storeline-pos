// F01-AC-001 / F01-FR-001 in the session store: first-run check, the held-back Owner session and
// the sign-in re-check. The backend is the stand-in; the store is the unit under test.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Session } from '../api/types';
import { ApiFault } from '../api/transport';

const { api } = vi.hoisted(() => ({
  api: {
    setToken: vi.fn(),
    holdsSessionToken: vi.fn(() => true),
    auth: {
      status: vi.fn(),
      setupOwner: vi.fn(),
      login: vi.fn(),
      logout: vi.fn(),
    },
  },
}));
vi.mock('../api/client', () => ({ api }));

import { session } from './session.svelte';

function owner(token = 'tok-owner'): Session {
  return {
    token,
    user: { id: 1, code: 'BOSS', full_name: 'Nadee Perera', roles: ['OWNER'] },
    permissions: [],
    settings: {},
    business_date: '2026-12-18',
  } as unknown as Session;
}

const form = { code: 'BOSS', full_name: 'Nadee Perera', password: 'secret1', pin: '2468' };

describe('session store: first-run set-up (F01-AC-001, F01-FR-001)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    api.auth.status.mockReset();
    api.auth.setupOwner.mockReset();
    api.auth.login.mockReset();
    localStorage.clear();
    session.current = null;
    session.pendingSetup = null;
    session.setupRequired = null;
  });

  it('f01_ac_001_checkSetup_reads_setup_required_and_never_throws', async () => {
    api.auth.status.mockResolvedValueOnce({
      setup_required: true,
      app_version: '1',
      schema_version: 9,
    });
    await session.checkSetup();
    expect(session.setupRequired).toBe(true);

    api.auth.status.mockRejectedValueOnce(new Error('network down'));
    await session.checkSetup();
    expect(session.setupRequired).toBeNull();
  });

  it('f01_fr_001_setupOwner_holds_the_session_until_the_recovery_code_is_acknowledged', async () => {
    api.auth.setupOwner.mockResolvedValue({
      recovery_code: 'ABCD-EFGH-JKLM-NPQR',
      session: owner(),
    });

    await session.setupOwner(form);

    expect(session.pendingSetup?.recoveryCode).toBe('ABCD-EFGH-JKLM-NPQR');
    // Not signed in yet: no session, no token handed to the transport, nothing saved.
    expect(session.user).toBeNull();
    expect(api.setToken).not.toHaveBeenCalled();
    expect(localStorage.getItem('storeline-proto:session')).toBeNull();
  });

  it('f01_fr_001_completeSetup_adopts_the_owner_session_and_leaves_set_up', async () => {
    api.auth.setupOwner.mockResolvedValue({ recovery_code: 'ABCD', session: owner('tok-42') });
    await session.setupOwner(form);

    session.completeSetup();

    expect(session.pendingSetup).toBeNull();
    expect(session.setupRequired).toBe(false);
    expect(session.user?.code).toBe('BOSS');
    expect(api.setToken).toHaveBeenLastCalledWith('tok-42');
    expect(JSON.parse(localStorage.getItem('storeline-proto:session') ?? '{}').token).toBe(
      'tok-42',
    );
  });

  it('f01_fr_001_completeSetup_without_a_pending_set_up_does_nothing', () => {
    session.completeSetup();
    expect(session.user).toBeNull();
    expect(api.setToken).not.toHaveBeenCalled();
  });

  it('f01_fr_001_a_refused_set_up_keeps_nothing_pending', async () => {
    api.auth.setupOwner.mockRejectedValue(new ApiFault({ code: 'CONFLICT', message: 'exists' }));
    await expect(session.setupOwner(form)).rejects.toMatchObject({ code: 'CONFLICT' });
    expect(session.pendingSetup).toBeNull();
  });

  it('f01_ac_001_a_failed_sign_in_asks_the_backend_again_and_rethrows', async () => {
    api.auth.login.mockRejectedValue(new ApiFault({ code: 'AUTH_INVALID', message: 'wrong' }));
    api.auth.status.mockResolvedValue({
      setup_required: true,
      app_version: '1',
      schema_version: 9,
    });

    await expect(session.login('BOSS', '0000')).rejects.toMatchObject({ code: 'AUTH_INVALID' });
    expect(api.auth.status).toHaveBeenCalledTimes(1);
    expect(session.setupRequired).toBe(true);
  });
});
