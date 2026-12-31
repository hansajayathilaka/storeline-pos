import { afterEach, expect, it, vi } from 'vitest';
import { api } from '../../lib/api/client';
import type { StockCount } from '../../lib/api/types';
import { StockCountState } from './stockCount.state.svelte';

afterEach(() => vi.restoreAllMocks());

it('the post of a count never uses the request id of its create, and a retry keeps its own', async () => {
  // The backend refuses an id that another command has used.
  const count = { id: 3, status: 'OPEN', mode: 'NORMAL', lines: [] } as unknown as StockCount;
  const create = vi.spyOn(api.stockCounts, 'create').mockResolvedValue(count);
  const post = vi
    .spyOn(api.stockCounts, 'post')
    .mockRejectedValueOnce(new Error('connection lost'))
    .mockResolvedValue({ count: { ...count, status: 'POSTED' } } as never);
  const vm = new StockCountState({}, '2026-12-15');
  await vm.start();
  expect(await vm.post()).toBe(false);
  expect(await vm.post()).toBe(true);

  const ids = post.mock.calls.map(([req]) => req.client_request_id);
  expect(ids[1]).toBe(ids[0]);
  expect(ids[0]).not.toBe(create.mock.calls[0]![0].client_request_id);
});
