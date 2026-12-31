// First run asks the business type: a general retail shop starts with the vehicle, mechanic and
// insurance modules off. A failed save never blocks the set-up.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import en from '../../lib/i18n/en.json';
import type { Session } from '../../lib/api/types';
import { ApiFault } from '../../lib/api/transport';

const { api } = vi.hoisted(() => ({
  api: {
    setToken: vi.fn(),
    holdsSessionToken: vi.fn(() => true),
    auth: { status: vi.fn(), setupOwner: vi.fn(), login: vi.fn(), logout: vi.fn() },
    admin: { updateSettings: vi.fn() },
  },
}));
vi.mock('../../lib/api/client', () => ({ api, prototypeTools: false }));

import LoginScreen from './LoginScreen.svelte';
import { session } from '../../lib/session/session.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';

const OFF = ['modules.vehicles', 'modules.mechanics', 'modules.insurance'].map((key) => ({
  key,
  value: false,
}));

/** The whole set-up from the keyboard: Enter moves on, the arrow (here: the option) picks the type. */
async function setUp(type?: string): Promise<void> {
  const user = userEvent.setup();
  render(LoginScreen);
  await user.keyboard('BOSS{Enter}Nadee Perera{Enter}');
  const box = screen.getByRole('combobox', { name: en['setup.businessType'] });
  expect(box).toHaveFocus();
  expect(box).toHaveDisplayValue(en['setup.businessType.VEHICLE_PARTS']);
  if (type) await user.selectOptions(box, type);
  await user.keyboard('{Enter}secret1{Enter}secret1{Enter}2468{Enter}2468{Enter}');
  await screen.findByTestId('recovery-code');
  // Saved while the recovery code is shown: closing the app here must not lose the choice.
  expect(api.admin.updateSettings).toHaveBeenCalledTimes(
    type === en['setup.businessType.GENERAL_RETAIL'] ? 1 : 0,
  );
  expect(toasts.items).toEqual([]);
  await user.click(screen.getByRole('checkbox'));
  await user.click(screen.getByRole('button', { name: en['setup.recovery.continue'] }));
}

describe('first run: business type', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    toasts.items = [];
    session.current = null;
    session.pendingSetup = null;
    session.setupRequired = true;
    api.admin.updateSettings.mockReset().mockResolvedValue([]);
    api.auth.setupOwner.mockResolvedValue({
      recovery_code: 'ABCD-EFGH-JKLM-NPQR',
      session: {
        token: 'tok-owner',
        user: { id: 1, code: 'BOSS', full_name: 'Nadee Perera', roles: ['OWNER'] },
        permissions: ['settings.*'],
        business_date: '2026-12-18',
        settings: {},
      } as unknown as Session,
    });
  });

  it('a vehicle parts shop keeps the defaults: nothing to save', async () => {
    await setUp();
    expect(session.user?.code).toBe('BOSS');
    expect(api.admin.updateSettings).not.toHaveBeenCalled();
    expect(session.setting('modules.vehicles', true)).toBe(true);
  });

  it('a general retail shop switches the three modules off before the recovery code is confirmed', async () => {
    await setUp(en['setup.businessType.GENERAL_RETAIL']);
    expect(api.admin.updateSettings).toHaveBeenCalledWith({ values: OFF });
    expect(api.setToken.mock.invocationCallOrder[0]).toBeLessThan(
      api.admin.updateSettings.mock.invocationCallOrder[0]!,
    );
    expect(api.setToken).toHaveBeenLastCalledWith('tok-owner');
    await waitFor(() => expect(session.setting('modules.vehicles', true)).toBe(false));
    expect(session.setting('modules.insurance', true)).toBe(false);
    expect(toasts.items).toEqual([]);
  });

  it('a failed save still finishes the set-up and says where to change it', async () => {
    api.admin.updateSettings.mockRejectedValue(
      new ApiFault({ code: 'INTERNAL', message: 'disk full' }),
    );
    await setUp(en['setup.businessType.GENERAL_RETAIL']);
    expect(session.user?.code).toBe('BOSS');
    expect(session.setupRequired).toBe(false);
    await waitFor(() => expect(toasts.items.at(-1)?.text).toBe(en['setup.businessTypeFailed']));
    expect(session.setting('modules.vehicles', true)).toBe(true);
  });
});
