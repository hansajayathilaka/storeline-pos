// BridgeTransport tests for first-run set-up (F01-AC-001, F01-FR-001): the public status check and
// the Owner creation. Pins the command names, the request the backend sees and the session returned.
import { describe, expect, it } from 'vitest';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend, backendSession } from './testing';
import { ApiFault } from '../transport';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => 'req-setup-1');
}

describe('BridgeTransport first-run set-up', () => {
  it('f01_ac_001_app_status_is_sent_as_is_and_reports_setup_required', async () => {
    const backend = new FakeBackend().on('app_status', () => ({
      setup_required: true,
      app_version: '0.1.0',
      schema_version: 12,
    }));
    const status = await bridge(backend).call<Record<string, never>, unknown>('app_status', {});

    expect(status).toEqual({ setup_required: true, app_version: '0.1.0', schema_version: 12 });
    expect(backend.requestsFor('app_status')).toEqual([{}]);
  });

  it('f01_fr_001_auth_setup_owner_sends_the_owner_fields_and_returns_code_and_session', async () => {
    const backend = new FakeBackend().on('auth_setup_owner', () => ({
      recovery_code: 'ABCD-EFGH-JKLM-NPQR',
      session: backendSession({ permissions: ['users.*'] }),
    }));
    const res = await bridge(backend).call<
      unknown,
      { recovery_code: string; session: { token: string } }
    >('auth_setup_owner', {
      code: 'BOSS',
      full_name: 'Nadee Perera',
      password: 'secret1',
      pin: '2468',
    });

    expect(backend.requestsFor('auth_setup_owner')).toEqual([
      { code: 'BOSS', full_name: 'Nadee Perera', password: 'secret1', pin: '2468' },
    ]);
    expect(res.recovery_code).toBe('ABCD-EFGH-JKLM-NPQR');
    expect(res.session.token).toBeTruthy();
  });

  it('f01_fr_001_auth_setup_owner_passes_backend_validation_through_with_its_fields', async () => {
    const backend = new FakeBackend().on('auth_setup_owner', () => {
      throw new ApiFault({
        code: 'VALIDATION',
        message: 'The PIN cannot be the same as the user code',
        details: { errors: [{ field: 'pin', code: 'PIN_EQUALS_CODE', message: 'x' }] },
      });
    });
    await expect(
      bridge(backend).call('auth_setup_owner', {
        code: 'BOSS',
        full_name: 'N',
        password: 'secret1',
        pin: 'BOSS',
      }),
    ).rejects.toMatchObject({ code: 'VALIDATION', details: { errors: [{ field: 'pin' }] } });
  });
});
