// The feedback comments of a shipped app: off until switched on, send-only, and no screen text.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CommentRecord } from './comments.svelte';
import { shopRemote } from './shopRemote';

const record: CommentRecord = {
  id: 'c-1',
  text: 'Total is hard to read',
  created_at: '2026-12-31T04:00:00.000Z',
  user_code: 'CASH',
  user_name: 'Test Cashier',
  screen: 'sales.invoice',
  tab_title: 'SECRET tab',
  url: 'http://secret.local/',
  x: 10.6,
  y: 20,
  page_x: 10,
  page_y: 20,
  viewport_w: 1366,
  viewport_h: 768,
  selector: '#total',
  element_text: 'SECRET customer 5,000.00',
  status: 'OPEN',
  pending: true,
};

const fetchMock = vi.fn<typeof fetch>();
const answer = (status: number) => fetchMock.mockResolvedValue(new Response('{}', { status }));

beforeEach(() => {
  localStorage.clear();
  fetchMock.mockReset();
  vi.stubGlobal('fetch', fetchMock);
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
  vi.resetModules();
});

describe('f02_fr_010 feedback comments of a shipped app', () => {
  it('sends only the allowed fields, never the text on the screen', async () => {
    answer(200);
    await shopRemote.add(record);

    const [url, init] = fetchMock.mock.calls[0]!;
    expect(String(url)).toContain('/shop_comments?documentId=c-1&');
    const body = String(init?.body);
    expect(body).not.toMatch(/secret/i);
    expect(JSON.parse(body)).toEqual({
      fields: {
        text: { stringValue: 'Total is hard to read' },
        created_at: { stringValue: '2026-12-31T04:00:00.000Z' },
        user_code: { stringValue: 'CASH' },
        user_name: { stringValue: 'Test Cashier' },
        screen: { stringValue: 'sales.invoice' },
        selector: { stringValue: '#total' },
        x: { integerValue: '11' },
        y: { integerValue: '20' },
        viewport_w: { integerValue: '1366' },
        viewport_h: { integerValue: '768' },
      },
    });
  });

  it('counts a repeated send as done and reports a refusal', async () => {
    answer(409);
    await expect(shopRemote.add(record)).resolves.toBeUndefined();
    answer(403);
    await expect(shopRemote.add(record)).rejects.toThrow('HTTP 403');
  });

  it('is off until switched on, then keeps sent comments on this computer', async () => {
    vi.stubEnv('VITE_PROTOTYPE', 'false');
    vi.resetModules();
    const { commentsSwitch } = await import('./commentsSwitch.svelte');
    expect(commentsSwitch.on).toBe(false);

    const store = await import('./comments.svelte');
    store.writeLocalComments([record]);
    answer(200);
    await store.comments.load();
    await vi.waitFor(() => expect(store.readLocalComments()[0]?.pending).toBe(false));
    await store.comments.load();
    expect(store.comments.comments.map((c) => c.id)).toEqual(['c-1']);
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});
