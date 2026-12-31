// `api.direct`: the backend's own command names and request types, with no translation in between.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BridgeTransport, HttpBridgeTransport } from './bridge/BridgeTransport';
import { createApi } from './client';
import { DIRECT_COMMANDS, type DirectCommand } from './contract/direct';
import { HttpTransport } from './HttpTransport';
import { TauriTransport } from './TauriTransport';
import { ApiFault, type Transport } from './transport';
import type { CommandMap } from './types';

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

type AnyReq = CommandMap[DirectCommand]['req'];

function backend(answer: (cmd: string) => unknown = (cmd) => ({ from: cmd })) {
  const calls: { cmd: string; req: unknown }[] = [];
  const tr: Transport = {
    async call<Req, Res>(cmd: string, req: Req): Promise<Res> {
      calls.push({ cmd, req });
      return answer(cmd) as Res;
    },
  } as Transport;
  return { calls, tr };
}

afterEach(() => {
  vi.unstubAllGlobals();
  invoke.mockReset();
});

describe('api.direct through the bridge', () => {
  it.each(DIRECT_COMMANDS)(
    '%s reaches the backend once, by its name, with its request',
    async (c) => {
      const { calls, tr } = backend();
      // Not the shape of any command: the bridge must not read, fill in or drop a field.
      const req = { client_request_id: 'r-1', amount: 125_050, qty: 1_500, nested: { bp: 250 } };
      const before = structuredClone(req);
      const res = await createApi(new BridgeTransport(tr)).direct(c, req as unknown as AnyReq);

      expect(calls).toEqual([{ cmd: c, req: before }]);
      expect(res).toEqual({ from: c });
    },
  );

  it('lists each command once', () => {
    expect(new Set(DIRECT_COMMANDS).size).toBe(DIRECT_COMMANDS.length);
  });

  it('keeps the warnings of a refusal, so a dialog can ask about them', async () => {
    const warnings = [{ code: 'OVERPAYMENT', key: 'overpayment', message: 'More', details: {} }];
    const { tr } = backend(() => {
      throw new ApiFault({ code: 'VALIDATION', message: 'Please', details: { warnings } });
    });
    await expect(
      createApi(new BridgeTransport(tr)).direct('supplier_payment_post', {} as never),
    ).rejects.toMatchObject({ code: 'VALIDATION', details: { warnings } });
  });
});

describe('api.direct and the session token', () => {
  it('web: the token of the session goes in the header, not in the body', async () => {
    const fetchMock = vi.fn((..._args: [string, RequestInit]) =>
      Promise.resolve(new Response('{}', { status: 200 })),
    );
    vi.stubGlobal('fetch', fetchMock);
    const api = createApi(new HttpBridgeTransport(new HttpTransport()));
    const headers = (i: number) => fetchMock.mock.calls[i]![1].headers as Record<string, string>;

    api.setToken('tok-1');
    await api.direct('users_unlock', { id: 4 });
    expect(fetchMock.mock.calls[0]![0]).toBe('/api/users_unlock');
    expect(headers(0).authorization).toBe('Bearer tok-1');
    expect(fetchMock.mock.calls[0]![1].body).toBe('{"id":4}');

    // F01-FR-010: recovery is public; after a logout no old token is sent.
    api.setToken(null);
    await api.direct('auth_recover_owner', {
      user_code: 'OWNER',
      recovery_code: 'AAAA',
      new_password: 'secret-1',
    });
    expect(headers(1).authorization).toBeUndefined();
  });

  it('desktop: the shell keeps the token, the webview sends only the request', async () => {
    invoke.mockResolvedValue({});
    const api = createApi(new BridgeTransport(new TauriTransport()));
    await api.direct('users_unlock', { id: 4 });
    expect(invoke).toHaveBeenCalledExactlyOnceWith('users_unlock', { req: { id: 4 } });
  });
});
