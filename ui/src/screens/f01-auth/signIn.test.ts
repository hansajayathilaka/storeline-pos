// F01 over the real bridge and a fake backend: own password and PIN, owner recovery, unlock, new role.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  backendError,
  backendRole,
  backendUser,
  type FakeBackend,
} from '../../lib/api/bridge/testing';
import * as runtime from '../../lib/api/runtime';
import type { Session } from '../../lib/api/types';
import { keys } from '../../lib/keyboard/manager.svelte';
import { session } from '../../lib/session/session.svelte';
import type { Tab } from '../../lib/shell/tabs.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';
import ChangeSecretDialog from './ChangeSecretDialog.svelte';
import LoginScreen from './LoginScreen.svelte';
import RolesScreen from './RolesScreen.svelte';
import UsersScreen from './UsersScreen.svelte';

vi.mock('../../lib/api/runtime', async () => {
  const { FakeBackend: Fake } = await import('../../lib/api/bridge/testing');
  const { BridgeTransport } = await import('../../lib/api/bridge/BridgeTransport');
  const fake = new Fake();
  return { transport: new BridgeTransport(fake), demo: null, prototypeTools: false, fake };
});

const backend = (runtime as unknown as { fake: FakeBackend }).fake;
const tab = (screenId: string): Tab => ({
  id: screenId,
  screen: screenId,
  params: {},
  title: screenId,
  state: {},
  dirty: false,
  ownerUserId: 1,
});
const toastText = () => toasts.items.map((i) => i.text).join(' | ');

let detach: () => void;
beforeAll(() => (detach = keys.attach(window)));
afterAll(() => {
  detach();
  session.current = null;
});
beforeEach(() => {
  backend.calls.length = 0;
  toasts.items = [];
  session.current = {
    business_date: '2026-12-15',
    permissions: ['users.*', 'roles.*'],
  } as unknown as Session;
});

describe('change my password or PIN (F01-FR-005)', () => {
  function open() {
    const onclose = vi.fn();
    render(ChangeSecretDialog, { onclose });
    return { user: userEvent.setup(), onclose };
  }
  beforeEach(() => backend.on('auth_change_secret', () => ({})));

  it('f01_fr_005 sends only what is changed', async () => {
    const { user, onclose } = open();
    await user.type(screen.getByLabelText('Current password'), 'old-pass');
    await user.type(screen.getByLabelText('New PIN'), '4821');
    await user.type(screen.getByLabelText('Confirm PIN'), '4821');
    await user.keyboard('{F5}');
    await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    expect(backend.requestsFor('auth_change_secret')).toEqual([
      { current_password: 'old-pass', new_pin: '4821' },
    ]);
  });

  it('refuses two different passwords, or nothing to change, before the backend is asked', async () => {
    const { user, onclose } = open();
    await user.type(screen.getByLabelText('Current password'), 'old-pass');
    await user.keyboard('{F5}');
    expect(await screen.findByText('Enter a new password or a new PIN.')).toBeInTheDocument();

    await user.type(screen.getByLabelText('New password'), 'secret-1');
    await user.type(screen.getByLabelText('Confirm password'), 'secret-2');
    await user.keyboard('{F5}');
    const message = await screen.findByText('The two passwords do not match.');
    expect(message.closest('[data-field]')).toHaveAttribute('data-field', 'repeat_password');

    expect(backend.count('auth_change_secret')).toBe(0);
    expect(onclose).not.toHaveBeenCalled();
  });

  it('a wrong current password keeps the dialog open', async () => {
    backend.on('auth_change_secret', () => {
      throw backendError('AUTH_INVALID', 'The current password is wrong');
    });
    const { user, onclose } = open();
    await user.type(screen.getByLabelText('Current password'), 'nope');
    await user.type(screen.getByLabelText('New PIN'), '4821');
    await user.type(screen.getByLabelText('Confirm PIN'), '4821');
    await user.keyboard('{F5}');
    expect(await screen.findByText('The current password is wrong')).toBeInTheDocument();
    expect(onclose).not.toHaveBeenCalled();
  });

  it('a new password must be sent as typed: sign-in does not trim it', async () => {
    const { user, onclose } = open();
    await user.type(screen.getByLabelText('Current password'), 'old-pass');
    await user.type(screen.getByLabelText('New password'), 'my secret ');
    await user.type(screen.getByLabelText('Confirm password'), 'my secret ');
    await user.keyboard('{F5}');
    await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    expect(backend.requestsFor('auth_change_secret')).toEqual([
      { current_password: 'old-pass', new_password: 'my secret ' },
    ]);
  });
});

describe('recover the Owner (F01-FR-010)', () => {
  async function open() {
    session.setupRequired = false;
    const user = userEvent.setup();
    render(LoginScreen);
    await user.click(screen.getByRole('button', { name: 'Owner forgot the password?' }));
    const box = await screen.findByRole('dialog', { name: 'Reset the Owner password' });
    const code = within(box).getByLabelText('User code');
    await user.clear(code);
    await user.type(code, 'owner');
    await user.type(within(box).getByLabelText('Recovery code'), 'AAAA-BBBB');
    await user.type(within(box).getByLabelText('New password'), 'new secret');
    return user;
  }

  it('f01_fr_010 shows the new recovery code before the login form comes back', async () => {
    backend.on('auth_recover_owner', () => ({ recovery_code: 'CCCC-DDDD' }));
    const user = await open();
    await user.keyboard('{F5}');
    expect(await screen.findByText(/CCCC-DDDD/)).toBeInTheDocument();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByRole('button', { name: /Sign in/ })).toBeNull();
    expect(backend.requestsFor('auth_recover_owner')).toEqual([
      { user_code: 'OWNER', recovery_code: 'AAAA-BBBB', new_password: 'new secret' },
    ]);
  });

  it('a short password is refused at its field and the code typed stays', async () => {
    backend.on('auth_recover_owner', () => {
      throw backendError('VALIDATION', 'Too short', {
        errors: [{ field: 'new_password', code: 'LENGTH', message: 'Too short' }],
      });
    });
    const user = await open();
    await user.keyboard('{F5}');
    const message = await screen.findByText('Too short');
    expect(message.closest('[data-field]')).toHaveAttribute('data-field', 'new_password');
    expect(screen.getByLabelText('Recovery code')).toHaveValue('AAAA-BBBB');
  });
});

describe('unlock a user (SEC-003)', () => {
  async function openUser(locked_until: string | null) {
    backend
      .on('users_list', () => ({ users: [backendUser({ id: 2, locked_until })] }))
      .on('roles_list', () => ({ roles: [backendRole()] }))
      .on('users_unlock', () => backendUser({ id: 2 }));
    const user = userEvent.setup();
    render(UsersScreen, { tab: tab('users.list') });
    const row = await screen.findByRole('row', { name: /CASH1/ });
    row.focus();
    await user.keyboard('{Enter}');
    const box = await screen.findByRole('dialog');
    return { user, row, box };
  }
  const inFiveMinutes = () => new Date(Date.now() + 300_000).toISOString();

  it('sec_003 the unlock button sends the user id and the list is read again', async () => {
    const { user, row, box } = await openUser(inFiveMinutes());
    expect(row).toHaveTextContent('Locked');
    await user.click(within(box).getByRole('button', { name: 'Unlock' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(backend.requestsFor('users_unlock')).toEqual([{ id: 2 }]);
    expect(backend.count('users_list')).toBe(2);
    expect(toastText()).toContain('can sign in again');
  });

  it('is not offered once the lock has run out', async () => {
    const { row, box } = await openUser(new Date(Date.now() - 1000).toISOString());
    expect(row).not.toHaveTextContent('Locked');
    expect(within(box).queryByRole('button', { name: 'Unlock' })).toBeNull();
  });
});

describe('new role (F01-FR-004)', () => {
  const CASHIER = backendRole({
    permissions: ['sales.post', 'receivables.receipt'],
    allows_pin: false,
    idle_minutes: 20,
  });

  async function open() {
    backend
      .on('roles_list', () => ({
        roles: [
          backendRole({ id: 1, code: 'OWNER', name: 'Owner', permissions: ['users.edit'] }),
          CASHIER,
        ],
      }))
      .on('permissions_catalogue', () => ({ permissions: [] }))
      .on('roles_create', (req) => backendRole({ id: 9, code: req.code, name: req.name }));
    const user = userEvent.setup();
    render(RolesScreen, { tab: tab('users.roles') });
    await waitFor(() => expect(backend.count('permissions_catalogue')).toBe(1));
    await screen.findAllByText('Cashier');
    await user.keyboard('{Insert}');
    const box = await screen.findByRole('dialog', { name: 'New role' });
    await user.keyboard('store{Enter}Store keeper');
    return { user, box };
  }

  it('f01_fr_004 copies the permissions and limits of the chosen role', async () => {
    const { user, box } = await open();
    // The Owner role is not a starting point: some of its permissions cannot be given away.
    expect(
      within(box)
        .getAllByRole('option')
        .map((o) => o.textContent),
    ).toEqual(['No permissions', 'Cashier']);
    await user.selectOptions(within(box).getByRole('combobox'), 'CASHIER');
    await user.keyboard('{F5}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(backend.requestsFor('roles_create')).toEqual([
      {
        client_request_id: expect.stringMatching(/.+/),
        code: 'STORE',
        name: 'Store keeper',
        permissions: ['sales.post', 'receivables.receipt'],
        allows_pin: false,
        idle_minutes: 20,
      },
    ]);
    expect(backend.count('roles_list')).toBe(2);
  });

  it('without a role to copy it has no permissions and leaves the limits to the backend', async () => {
    const { user } = await open();
    await user.keyboard('{F5}');
    await waitFor(() => expect(backend.count('roles_create')).toBe(1));
    expect(backend.requestsFor('roles_create')).toEqual([
      {
        client_request_id: expect.stringMatching(/.+/),
        code: 'STORE',
        name: 'Store keeper',
        permissions: [],
      },
    ]);
  });
});
