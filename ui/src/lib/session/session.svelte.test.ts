import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Session } from '../api/types';

const { api } = vi.hoisted(() => ({
  api: {
    setToken: vi.fn(),
    holdsSessionToken: vi.fn(),
    auth: { login: vi.fn(), logout: vi.fn() },
  },
}));
vi.mock('../api/client', () => ({ api }));

import { session } from './session.svelte';

function sessionFor(code: string, token: string): Session {
  return {
    token,
    user: { code, full_name: code, roles: ['CASHIER'] },
    permissions: [],
    settings: {},
    business_date: '2026-12-15',
  } as unknown as Session;
}

describe('session quick switch (F01-FR-006)', () => {
  beforeEach(() => {
    api.setToken.mockReset();
    api.holdsSessionToken.mockReset();
    api.auth.login.mockReset();
    api.auth.logout.mockReset();
    api.auth.logout.mockResolvedValue(undefined);
    session.current = sessionFor('OWNER', 'token-owner');
  });

  it('f01_fr_006_switch_user_in_tauri_keeps_the_new_session', async () => {
    // Tauri: the shell ends the previous session in Rust when the login succeeds.
    api.holdsSessionToken.mockReturnValue(false);
    api.auth.login.mockResolvedValue(sessionFor('CASHIER', 'token-cashier'));

    await session.switchUser('CASHIER', '1234');

    expect(api.auth.logout).not.toHaveBeenCalled();
    expect(session.user?.code).toBe('CASHIER');
    expect(api.setToken).toHaveBeenLastCalledWith('token-cashier');
  });

  it('f01_fr_006_switch_user_over_http_ends_the_previous_session_with_its_token', async () => {
    // HTTP/mock: the webview holds the token, so it ends the old session itself.
    api.holdsSessionToken.mockReturnValue(true);
    api.auth.login.mockResolvedValue(sessionFor('CASHIER', 'token-cashier'));

    await session.switchUser('CASHIER', '1234');

    expect(api.setToken.mock.calls[0]?.[0]).toBe('token-owner');
    expect(api.auth.logout).toHaveBeenCalledTimes(1);
    expect(session.user?.code).toBe('CASHIER');
  });
});
