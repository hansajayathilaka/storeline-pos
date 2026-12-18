// F01-FR-001 / F01-AC-001: first-run Owner set-up on the login screen. Routing, validation messages,
// backend field errors, the one-time recovery code and the hand-over to the signed-in session.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import LoginScreen from './LoginScreen.svelte';
import { ApiFault } from '../../lib/api/transport';
import type { Session } from '../../lib/api/types';

const { api, flags } = vi.hoisted(() => ({
  api: {
    setToken: vi.fn(),
    holdsSessionToken: vi.fn(() => true),
    auth: {
      status: vi.fn(),
      setupOwner: vi.fn(),
      login: vi.fn(),
      logout: vi.fn(),
      demoUsers: vi.fn(),
      restoreSession: vi.fn(),
    },
  },
  flags: { prototypeTools: false },
}));
vi.mock('../../lib/api/client', () => ({
  api,
  get prototypeTools() {
    return flags.prototypeTools;
  },
}));

import { session } from '../../lib/session/session.svelte';

function ownerSession(): Session {
  return {
    token: 'tok-owner',
    user: { id: 1, code: 'BOSS', full_name: 'Nadee Perera', roles: ['OWNER'] },
    permissions: ['users.*'],
    business_date: '2026-12-18',
    idle_minutes: 30,
    settings: {},
  } as unknown as Session;
}

async function fillValid(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  await user.type(screen.getByLabelText('User code'), 'boss');
  await user.type(screen.getByLabelText('Full name'), 'Nadee Perera');
  await user.type(screen.getByLabelText('Password', { exact: true }), 'secret1');
  await user.type(screen.getByLabelText('Confirm password'), 'secret1');
  await user.type(screen.getByLabelText('PIN', { exact: true }), '2468');
  await user.type(screen.getByLabelText('Confirm PIN'), '2468');
}

describe('first-run Owner set-up (F01-FR-001, F01-AC-001)', () => {
  beforeEach(() => {
    Object.values(api.auth).forEach((fn) => fn.mockReset());
    api.auth.demoUsers.mockResolvedValue([]);
    api.setToken.mockReset();
    flags.prototypeTools = false;
    session.current = null;
    session.pendingSetup = null;
    session.setupRequired = null;
  });

  it('f01_ac_001_routes_to_the_set_up_form_and_never_offers_sign_in_on_an_empty_database', () => {
    session.setupRequired = true;
    render(LoginScreen);

    expect(screen.getByRole('heading', { name: 'Set up the Owner account' })).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Sign in' })).toBeNull();
    expect(screen.queryByLabelText('PIN or password')).toBeNull();
    expect(screen.getByLabelText('User code')).toHaveFocus();
  });

  it('f01_ac_001_shows_sign_in_once_an_owner_exists', () => {
    session.setupRequired = false;
    render(LoginScreen);

    expect(screen.getByRole('heading', { name: 'Sign in' })).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Set up the Owner account' })).toBeNull();
  });

  it('f01_fr_001_validation_names_each_bad_field_before_the_backend_is_asked', async () => {
    session.setupRequired = true;
    const user = userEvent.setup();
    render(LoginScreen);

    await user.click(screen.getByRole('button', { name: /Create Owner account/ }));

    expect(
      screen.getByText('Use 2–20 letters, digits or hyphens for the user code.'),
    ).toBeVisible();
    expect(screen.getByText("Enter the Owner's full name.")).toBeVisible();
    expect(screen.getByRole('alert')).toHaveTextContent('Check the highlighted fields.');
    expect(api.auth.setupOwner).not.toHaveBeenCalled();
  });

  it('f01_fr_001_validation_checks_password_length_match_and_pin_rules', async () => {
    session.setupRequired = true;
    const user = userEvent.setup();
    render(LoginScreen);

    await user.type(screen.getByLabelText('User code'), 'BOSS');
    await user.type(screen.getByLabelText('Full name'), 'Nadee');
    await user.type(screen.getByLabelText('Password', { exact: true }), '123');
    await user.type(screen.getByLabelText('Confirm password'), '123');
    await user.type(screen.getByLabelText('PIN', { exact: true }), '12');
    await user.type(screen.getByLabelText('Confirm PIN'), '12');
    await user.click(screen.getByRole('button', { name: /Create Owner account/ }));
    expect(screen.getByText('The password must be at least 6 characters.')).toBeVisible();
    expect(screen.getByText('The PIN must be 4–6 digits.')).toBeVisible();

    // Mismatched confirmations, then a PIN equal to the code.
    await user.clear(screen.getByLabelText('Password', { exact: true }));
    await user.type(screen.getByLabelText('Password', { exact: true }), 'secret1');
    await user.clear(screen.getByLabelText('Confirm password'));
    await user.type(screen.getByLabelText('Confirm password'), 'secret2');
    await user.clear(screen.getByLabelText('PIN', { exact: true }));
    await user.type(screen.getByLabelText('PIN', { exact: true }), 'BOSS');
    await user.click(screen.getByRole('button', { name: /Create Owner account/ }));
    expect(screen.getByText('The two passwords do not match.')).toBeVisible();
    expect(screen.getByText('The PIN must use digits only.')).toBeVisible();
    expect(api.auth.setupOwner).not.toHaveBeenCalled();
  });

  it('f01_fr_001_backend_validation_errors_are_shown_on_their_fields', async () => {
    session.setupRequired = true;
    api.auth.setupOwner.mockRejectedValue(
      new ApiFault({
        code: 'VALIDATION',
        message: 'The PIN must be 4–6 digits',
        details: {
          errors: [{ field: 'pin', code: 'PIN_LENGTH', message: 'The PIN must be 4–6 digits' }],
        },
      }),
    );
    const user = userEvent.setup();
    render(LoginScreen);
    await fillValid(user);
    await user.click(screen.getByRole('button', { name: /Create Owner account/ }));

    expect(await screen.findByText('The PIN must be 4–6 digits.')).toBeVisible();
    expect(screen.getByRole('alert')).toHaveTextContent('Check the highlighted fields.');
    // The secrets are cleared after a refusal; the form stays for another try.
    expect(screen.getByLabelText('Password', { exact: true })).toHaveValue('');
    expect(session.pendingSetup).toBeNull();
  });

  it('f01_fr_001_success_shows_the_recovery_code_then_opens_the_owner_session', async () => {
    session.setupRequired = true;
    api.auth.setupOwner.mockResolvedValue({
      recovery_code: 'ABCD-EFGH-JKLM-NPQR',
      session: ownerSession(),
    });
    const user = userEvent.setup();
    render(LoginScreen);
    await fillValid(user);
    await user.click(screen.getByRole('button', { name: /Create Owner account/ }));

    // The request carries the trimmed, upper-case code and the secrets as typed.
    expect(api.auth.setupOwner).toHaveBeenCalledWith({
      code: 'BOSS',
      full_name: 'Nadee Perera',
      password: 'secret1',
      pin: '2468',
    });
    // The recovery code is shown; the dashboard is not open yet.
    expect(await screen.findByRole('heading', { name: 'Owner account created' })).toBeVisible();
    expect(screen.getByTestId('recovery-code')).toHaveTextContent('ABCD-EFGH-JKLM-NPQR');
    expect(screen.getByRole('alert')).toHaveTextContent('cannot be shown again');
    expect(session.user).toBeNull();

    // Continue stays disabled until the owner confirms the code is stored.
    const cont = screen.getByRole('button', { name: 'Continue to Storeline' });
    expect(cont).toBeDisabled();
    await user.click(screen.getByRole('checkbox'));
    expect(cont).toBeEnabled();
    await user.click(cont);

    expect(session.user?.code).toBe('BOSS');
    expect(api.setToken).toHaveBeenLastCalledWith('tok-owner');
    expect(session.setupRequired).toBe(false);
    expect(session.pendingSetup).toBeNull();
  });

  it('f01_fr_001_keyboard_moves_field_to_field_and_enter_on_the_last_field_creates_the_owner', async () => {
    session.setupRequired = true;
    api.auth.setupOwner.mockResolvedValue({
      recovery_code: 'AAAA-BBBB-CCCC-DDDD',
      session: ownerSession(),
    });
    const user = userEvent.setup();
    render(LoginScreen);
    await user.type(screen.getByLabelText('User code'), 'BOSS{Enter}');
    expect(screen.getByLabelText('Full name')).toHaveFocus();
    await user.type(screen.getByLabelText('Full name'), 'Nadee Perera{Enter}');
    await user.type(screen.getByLabelText('Password', { exact: true }), 'secret1{Enter}');
    expect(screen.getByLabelText('Confirm password')).toHaveFocus();
    await user.type(screen.getByLabelText('Confirm password'), 'secret1{Enter}');
    await user.type(screen.getByLabelText('PIN', { exact: true }), '2468{Enter}');
    await user.type(screen.getByLabelText('Confirm PIN'), '2468{Enter}');

    expect(await screen.findByTestId('recovery-code')).toHaveTextContent('AAAA-BBBB-CCCC-DDDD');
  });

  it('f01_fr_001_a_conflict_says_so_and_keeps_the_form', async () => {
    session.setupRequired = true;
    api.auth.setupOwner.mockRejectedValue(
      new ApiFault({ code: 'CONFLICT', message: 'The Owner account already exists' }),
    );
    const user = userEvent.setup();
    render(LoginScreen);
    await fillValid(user);
    await user.click(screen.getByRole('button', { name: /Create Owner account/ }));

    expect(await screen.findByRole('alert')).toHaveTextContent('The Owner account already exists');
    expect(screen.getByRole('heading', { name: 'Set up the Owner account' })).toBeInTheDocument();
  });

  it('f01_fr_001_a_reload_warning_guards_the_recovery_code', async () => {
    session.pendingSetup = { recoveryCode: 'ABCD-EFGH-JKLM-NPQR', session: ownerSession() };
    render(LoginScreen);
    const event = new Event('beforeunload', { cancelable: true }) as BeforeUnloadEvent;
    window.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  });

  it('f01_ac_001_a_failed_sign_in_rechecks_setup_and_switches_to_set_up', async () => {
    session.setupRequired = false;
    api.auth.login.mockRejectedValue(new ApiFault({ code: 'AUTH_INVALID', message: 'wrong' }));
    api.auth.status.mockResolvedValue({
      setup_required: true,
      app_version: '1',
      schema_version: 1,
    });
    render(LoginScreen);
    const user = userEvent.setup();
    await user.type(screen.getByLabelText('User code'), 'BOSS{Enter}');
    await user.type(screen.getByLabelText('PIN or password'), '1234{Enter}');

    await waitFor(() =>
      expect(screen.getByRole('heading', { name: 'Set up the Owner account' })).toBeInTheDocument(),
    );
  });

  it('production build: the set-up form has no demo accounts and no prototype wording', () => {
    session.setupRequired = true;
    render(LoginScreen);
    const form = screen.getByRole('form', { name: 'Set up the Owner account' });
    expect(within(form).queryByText(/Demo|PROTOTYPE/i)).toBeNull();
    expect(api.auth.demoUsers).not.toHaveBeenCalled();
  });
});
