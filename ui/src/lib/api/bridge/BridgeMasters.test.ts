// BridgeTransport tests for F22 master-data import: the preview and the apply pass the package and the
// file name through unchanged; a successful apply clears the reference cache so pickers read the new
// lists; a refused apply leaves the cache alone.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BridgeTransport } from './BridgeTransport';
import { RefCache } from './refs';
import { FakeBackend, backendError } from './testing';
import type { MastersImportApplyResponse } from '../generated/MastersImportApplyResponse';
import type { MastersImportPreviewResponse } from '../generated/MastersImportPreviewResponse';

const PACKAGE = '{"format":"storeline-seed"}';

function preview(over: Partial<MastersImportPreviewResponse> = {}): MastersImportPreviewResponse {
  return {
    company_name: 'Test Motors',
    generated_from: 'synthetic',
    can_apply: true,
    blocked_reason: null,
    counts: [{ entity: 'items', file: 2, inserted: 2, updated: 0, unchanged: 0, rejected: 0 }],
    errors: [],
    issues: [],
    ...over,
  };
}

function applied(over: Partial<MastersImportApplyResponse> = {}): MastersImportApplyResponse {
  return {
    company_name: 'Test Motors',
    source_name: 'masters.json',
    applied_at: '2026-12-18T04:30:00.000Z',
    counts: [{ entity: 'items', file: 2, inserted: 2, updated: 0, unchanged: 0, rejected: 0 }],
    issues: [],
    ...over,
  };
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe('F22 master data import', () => {
  it('preview sends the package text and the file name and returns the check unchanged', async () => {
    const seen: unknown[] = [];
    const backend = new FakeBackend().on('masters_import_preview', (req) => {
      seen.push(req);
      return preview();
    });
    const bridge = new BridgeTransport(backend, () => 'req-1');
    const res = await bridge.call<unknown, MastersImportPreviewResponse>('masters_import_preview', {
      content: PACKAGE,
      file_name: 'buddhika-masters.json',
    });
    expect(seen).toEqual([{ content: PACKAGE, file_name: 'buddhika-masters.json' }]);
    expect(res.can_apply).toBe(true);
    expect(res.counts[0]?.inserted).toBe(2);
  });

  it('apply sends the client request id it was given and clears the reference cache on success', async () => {
    const clear = vi.spyOn(RefCache.prototype, 'clear');
    const seen: unknown[] = [];
    const backend = new FakeBackend().on('masters_import_apply', (req) => {
      seen.push(req);
      return applied();
    });
    const bridge = new BridgeTransport(backend, () => 'req-generated');
    const res = await bridge.call<unknown, MastersImportApplyResponse>('masters_import_apply', {
      content: PACKAGE,
      client_request_id: 'masters-abc-123',
      file_name: 'masters.json',
    });
    expect(seen).toEqual([
      { content: PACKAGE, client_request_id: 'masters-abc-123', file_name: 'masters.json' },
    ]);
    expect(res.source_name).toBe('masters.json');
    expect(clear).toHaveBeenCalledTimes(1);
  });

  it('a refused apply is reported and leaves the reference cache alone', async () => {
    const clear = vi.spyOn(RefCache.prototype, 'clear');
    const backend = new FakeBackend().on('masters_import_apply', () => {
      throw backendError('CONFLICT', 'This database already holds posted documents');
    });
    const bridge = new BridgeTransport(backend, () => 'req-generated');
    await expect(
      bridge.call('masters_import_apply', {
        content: PACKAGE,
        client_request_id: 'masters-refused',
      }),
    ).rejects.toMatchObject({ code: 'CONFLICT' });
    expect(clear).not.toHaveBeenCalled();
  });
});
