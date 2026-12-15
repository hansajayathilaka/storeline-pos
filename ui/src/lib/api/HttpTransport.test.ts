import { afterEach, describe, expect, it, vi } from 'vitest';
import { HttpTransport } from './HttpTransport';
import { isApiError } from './transport';

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

async function rejection(p: Promise<unknown>): Promise<{ code: string; message: string }> {
  try {
    await p;
  } catch (e) {
    if (isApiError(e)) return { code: e.code, message: e.message };
    throw e;
  }
  throw new Error('expected rejection');
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('HttpTransport (plan §7)', () => {
  it('POSTs to /api/<cmd> with a JSON body and bearer token', async () => {
    const fetchMock = vi.fn().mockResolvedValue(jsonResponse(200, { id: 1 }));
    vi.stubGlobal('fetch', fetchMock);
    const t = new HttpTransport();
    t.setToken('abc123');

    await t.call('items_get', { id: 1 });

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/items_get');
    expect(init.method).toBe('POST');
    expect((init.headers as Record<string, string>).authorization).toBe('Bearer abc123');
    expect((init.headers as Record<string, string>)['content-type']).toBe('application/json');
    expect(init.body).toBe(JSON.stringify({ id: 1 }));
  });

  it('omits the authorization header when no token is set', async () => {
    const fetchMock = vi.fn().mockResolvedValue(jsonResponse(200, {}));
    vi.stubGlobal('fetch', fetchMock);
    const t = new HttpTransport();

    await t.call('items_search', {});

    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect((init.headers as Record<string, string>).authorization).toBeUndefined();
  });

  it('returns the parsed body on success', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(jsonResponse(200, { hits: [1, 2] })));
    const t = new HttpTransport();

    await expect(t.call('items_search', {})).resolves.toEqual({ hits: [1, 2] });
  });

  it('maps an ApiError body to an ApiFault with code and message', async () => {
    vi.stubGlobal(
      'fetch',
      vi
        .fn()
        .mockResolvedValue(jsonResponse(401, { code: 'AUTH_REQUIRED', message: 'Please log in' })),
    );
    const t = new HttpTransport();

    await expect(rejection(t.call('items_search', {}))).resolves.toEqual({
      code: 'AUTH_REQUIRED',
      message: 'Please log in',
    });
  });

  it('falls back to INTERNAL when the error body is not an ApiError', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('not json', { status: 500 })));
    const t = new HttpTransport();

    const err = await rejection(t.call('items_search', {}));
    expect(err.code).toBe('INTERNAL');
    expect(err.message).toContain('500');
  });
});
