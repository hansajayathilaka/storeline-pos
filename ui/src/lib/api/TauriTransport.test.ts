import { invoke } from '@tauri-apps/api/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { TauriTransport, toFault } from './TauriTransport';
import { ApiFault, isApiError } from './transport';
import type { ApiError } from './types';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

/** The rejection value of `p` as an ApiError-shaped object (fails the test if it resolves). */
async function rejection(p: Promise<unknown>): Promise<ApiError> {
  try {
    await p;
  } catch (e) {
    if (isApiError(e)) return e;
    throw e;
  }
  throw new Error('expected rejection');
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe('TauriTransport (slice 8)', () => {
  it('invokes the command of the same name with the request wrapped as { req }', async () => {
    invokeMock.mockResolvedValue({ id: 7 });
    const t = new TauriTransport();

    await t.call('items_get', { id: 7 });

    expect(invokeMock).toHaveBeenCalledTimes(1);
    expect(invokeMock).toHaveBeenCalledWith('items_get', { req: { id: 7 } });
  });

  it('passes the command result through unchanged', async () => {
    invokeMock.mockResolvedValue({ hits: [1, 2] });
    await expect(new TauriTransport().call('items_search', {})).resolves.toEqual({ hits: [1, 2] });
  });

  it('sends no bearer token: the session is held in Rust', async () => {
    invokeMock.mockResolvedValue({});
    const t = new TauriTransport();
    expect('setToken' in t).toBe(false);

    await t.call('company_get', {});

    expect(invokeMock.mock.calls[0]?.[1]).toEqual({ req: {} });
  });

  it('re-throws a backend ApiError rejection as an ApiFault with code and message', async () => {
    invokeMock.mockRejectedValue({ code: 'AUTH_REQUIRED', message: 'Please log in' });

    const err = await rejection(new TauriTransport().call('items_search', {}));

    expect(err).toBeInstanceOf(ApiFault);
    expect(err.code).toBe('AUTH_REQUIRED');
    expect(err.message).toBe('Please log in');
  });

  it('keeps the field details of a validation ApiError', async () => {
    invokeMock.mockRejectedValue({
      code: 'VALIDATION',
      message: 'Check the highlighted fields',
      details: { fields: [{ field: 'code', code: 'REQUIRED', message: 'Enter a code' }] },
    });

    const err = await rejection(new TauriTransport().call('items_create', {}));

    expect(err.code).toBe('VALIDATION');
    expect(err.details).toEqual({
      fields: [{ field: 'code', code: 'REQUIRED', message: 'Enter a code' }],
    });
  });

  it('reports INTERNAL when the rejection is not an ApiError (unknown command, bad arguments)', async () => {
    invokeMock.mockRejectedValue('command items_nope not found');

    const err = await rejection(new TauriTransport().call('items_search', {}));

    expect(err.code).toBe('INTERNAL');
    expect(err.message).not.toContain('items_nope');
  });
});

describe('toFault', () => {
  it('returns an ApiFault with the backend code and message', () => {
    const fault = toFault({ code: 'INTERNAL', message: 'Something went wrong', error_id: 'e-1' });
    expect(fault.name).toBe('ApiFault');
    expect(fault.code).toBe('INTERNAL');
    expect(fault.message).toBe('Something went wrong');
  });
});
