import { afterEach, describe, expect, it, vi } from 'vitest';
import { createApi } from './client';
import { HttpTransport } from './HttpTransport';
import { MockTransport } from './mock/MockTransport';
import { TauriTransport } from './TauriTransport';
import type { Transport } from './transport';
import type { Session } from './types';

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const SESSION = {
  token: '',
  user: { code: 'OWNER', full_name: 'Shop Owner', roles: ['OWNER'] },
  permissions: [],
  settings: {},
  business_date: '2026-12-15',
} as unknown as Session;

function jsonResponse(body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { 'content-type': 'application/json' },
  });
}

/** A transport that records every command name it is sent, and answers `{}` (or `[]`). */
function recorder(): { tr: Transport; sent: string[] } {
  const sent: string[] = [];
  const tr: Transport = {
    async call<Res>(cmd: string): Promise<Res> {
      sent.push(cmd);
      return (cmd === 'proto_demo_users' ? [] : {}) as Res;
    },
  } as Transport;
  return { tr, sent };
}

afterEach(() => {
  vi.unstubAllGlobals();
  invoke.mockReset();
});

describe('api client: prototype-only commands (slice 8)', () => {
  it('desktop: restoreSession asks the Rust session command auth_session, not a proto helper', async () => {
    invoke.mockResolvedValue(SESSION);
    const api = createApi(new TauriTransport());

    await expect(api.auth.restoreSession()).resolves.toEqual(SESSION);

    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith('auth_session', { req: {} });
  });

  it('desktop: demo accounts are not requested and the login form gets an empty list', async () => {
    const api = createApi(new TauriTransport());

    await expect(api.auth.demoUsers()).resolves.toEqual([]);

    expect(invoke).not.toHaveBeenCalled();
  });

  it('HTTP: restoreSession posts to /api/auth_session and demo accounts are not requested', async () => {
    const fetchMock = vi.fn().mockResolvedValue(jsonResponse(SESSION));
    vi.stubGlobal('fetch', fetchMock);
    const api = createApi(new HttpTransport());

    await api.auth.restoreSession();
    await expect(api.auth.demoUsers()).resolves.toEqual([]);

    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe('/api/auth_session');
  });

  it('prototype (mock): restoreSession uses proto_session_get and demo accounts use proto_demo_users', async () => {
    const mock = new MockTransport({ latency: 'zero', persist: false });
    const spy = vi.spyOn(mock, 'call');
    const api = createApi(mock);

    await api.auth.restoreSession().catch(() => undefined); // no login yet, so it is refused
    const accounts = await api.auth.demoUsers();

    expect(spy.mock.calls[0]?.[0]).toBe('proto_session_get');
    expect(spy.mock.calls[1]?.[0]).toBe('proto_demo_users');
    expect(accounts.length).toBeGreaterThan(0);
  });

  it('no proto_ command is sent by the session restore or the login form on a non-mock transport', async () => {
    const { tr, sent } = recorder();
    const api = createApi(tr);

    await api.auth.restoreSession();
    await api.auth.demoUsers();

    expect(sent).toEqual(['auth_session']);
    expect(sent.filter((cmd) => cmd.startsWith('proto_'))).toEqual([]);
  });
});
