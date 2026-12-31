// F16-FR-001 chart of accounts over the real bridge and a fake backend.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { backendError, type FakeBackend } from '../../lib/api/bridge/testing';
import type { GlAccount } from '../../lib/api/generated/GlAccount';
import * as runtime from '../../lib/api/runtime';
import type { Session } from '../../lib/api/types';
import { t } from '../../lib/i18n';
import { keys } from '../../lib/keyboard/manager.svelte';
import { session } from '../../lib/session/session.svelte';
import { ACCOUNT_TYPES, SUB_TYPES } from './chart';
import ChartScreen from './ChartScreen.svelte';

vi.mock('../../lib/api/runtime', async () => {
  const { FakeBackend: Fake } = await import('../../lib/api/bridge/testing');
  const { BridgeTransport } = await import('../../lib/api/bridge/BridgeTransport');
  const fake = new Fake();
  return { transport: new BridgeTransport(fake), demo: null, prototypeTools: false, fake };
});

const backend = (runtime as unknown as { fake: FakeBackend }).fake;

const account = (over: Partial<GlAccount> = {}): GlAccount => ({
  id: 61,
  code: '6100',
  name: 'Rent',
  type: 'EXPENSE',
  sub_type: 'OPERATING_EXPENSE',
  parent_id: null,
  is_control: false,
  control_kind: null,
  is_cash: false,
  is_bank: false,
  allow_manual: true,
  is_active: true,
  has_postings: false,
  row_version: 3,
  ...over,
});

let detach: () => void;
beforeAll(() => (detach = keys.attach(window)));
afterAll(() => {
  detach();
  session.current = null;
});
beforeEach(() => {
  backend.calls.length = 0;
  session.current = {
    business_date: '2026-12-15',
    permissions: ['gl.*'],
  } as unknown as Session;
  backend
    .on('gl_accounts_list', () => ({
      accounts: [
        account(),
        account({ id: 62, code: '6200', name: 'Wages', has_postings: true }),
        account({
          id: 21,
          code: '2100',
          name: 'Suppliers',
          type: 'LIABILITY',
          sub_type: 'PAYABLE',
          is_control: true,
          control_kind: 'AP',
          allow_manual: false,
        }),
      ],
    }))
    .on('gl_accounts_create', () => account())
    .on('gl_accounts_update', () => account());
});

async function open() {
  render(ChartScreen, {
    tab: {
      id: 'c',
      screen: 'accounts.chart',
      params: {},
      title: 'c',
      state: {},
      dirty: false,
      ownerUserId: 1,
    },
  });
  await screen.findByRole('row', { name: /Rent/ });
  return userEvent.setup();
}
async function edit(name: RegExp) {
  const user = await open();
  screen.getByRole('row', { name }).focus();
  await user.keyboard('{Enter}');
  return { user, box: await screen.findByRole('dialog', { name: 'Edit account' }) };
}
const closed = () => waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

describe('chart of accounts (F16-FR-001)', () => {
  it('f16_fr_001 a new account is an expense unless another type is chosen', async () => {
    const user = await open();
    await user.keyboard('{Insert}');
    await screen.findByRole('dialog', { name: 'New account' });
    await user.keyboard('6990{Enter}Tea and meals{F5}');
    await closed();
    expect(backend.requestsFor('gl_accounts_create')).toEqual([
      {
        client_request_id: expect.stringMatching(/.+/),
        code: '6990',
        name: 'Tea and meals',
        type: 'EXPENSE',
        sub_type: 'OPERATING_EXPENSE',
        allow_manual: true,
      },
    ]);
    expect(backend.count('gl_accounts_list')).toBe(2);
  });

  it.each(ACCOUNT_TYPES)(
    'a new %s account offers and sends only sub-types of its type',
    async (type) => {
      const user = await open();
      await user.keyboard('{Insert}');
      const box = await screen.findByRole('dialog', { name: 'New account' });
      await user.keyboard('1990{Enter}X');
      await user.selectOptions(within(box).getByLabelText('Type'), type);
      const group = within(box).getByLabelText('Group');
      expect(
        within(group)
          .getAllByRole('option')
          .map((o) => (o as HTMLOptionElement).value),
      ).toEqual([...SUB_TYPES[type]]);
      const last = SUB_TYPES[type].at(-1)!;
      await user.selectOptions(group, last);
      await user.keyboard('{F5}');
      await closed();
      expect(backend.requestsFor('gl_accounts_create')[0]).toMatchObject({ type, sub_type: last });
    },
  );

  it('every type and sub-type has a label', () => {
    for (const type of ACCOUNT_TYPES) {
      expect(t(`ledger.chart.type.${type}`)).not.toContain('ledger.');
      for (const sub of SUB_TYPES[type])
        expect(t(`ledger.chart.sub.${sub}`)).not.toContain('ledger.');
    }
  });

  it('an account without postings can change its code, type and status', async () => {
    const { user, box } = await edit(/Rent/);
    const code = within(box).getByLabelText('Code');
    expect(code).toBeEnabled();
    await user.clear(code);
    await user.type(code, '6101');
    await user.click(within(box).getByRole('checkbox', { name: /active/i }));
    await user.keyboard('{F5}');
    await closed();
    expect(backend.requestsFor('gl_accounts_update')).toEqual([
      {
        id: 61,
        name: 'Rent',
        code: '6101',
        type: 'EXPENSE',
        sub_type: 'OPERATING_EXPENSE',
        allow_manual: true,
        is_active: false,
        row_version: 3,
      },
    ]);
  });

  it('an account with postings keeps its code and type; only the rest is sent', async () => {
    const { user, box } = await edit(/Wages/);
    expect(within(box).getByLabelText('Code')).toBeDisabled();
    expect(within(box).getByLabelText('Type')).toBeDisabled();
    expect(within(box).getByLabelText('Group')).toBeDisabled();
    await user.keyboard('{F5}');
    await closed();
    expect(backend.requestsFor('gl_accounts_update')).toEqual([
      { id: 62, name: 'Wages', allow_manual: true, is_active: true, row_version: 3 },
    ]);
  });

  it('f16_br_002 a control account cannot be opened to manual entries', async () => {
    const { user, box } = await edit(/Suppliers/);
    expect(within(box).getByRole('checkbox', { name: /vouchers and journals/ })).toBeDisabled();
    await user.keyboard('{F5}');
    await closed();
    expect(backend.requestsFor('gl_accounts_update')).toEqual([
      { id: 21, name: 'Suppliers', is_active: true, row_version: 3 },
    ]);
  });

  it('a used code is refused in the dialog', async () => {
    backend.on('gl_accounts_create', () => {
      throw backendError('CONFLICT', 'Account code 6100 is already used');
    });
    const user = await open();
    await user.keyboard('{Insert}');
    await screen.findByRole('dialog', { name: 'New account' });
    await user.keyboard('6100{Enter}Again{F5}');
    expect(await screen.findByText('Account code 6100 is already used')).toBeInTheDocument();
  });

  it('a user who may only look cannot add or edit', async () => {
    session.current = {
      business_date: '2026-12-15',
      permissions: ['gl.view'],
    } as unknown as Session;
    const user = await open();
    await user.keyboard('{Insert}');
    screen.getByRole('row', { name: /Rent/ }).focus();
    await user.keyboard('{Enter}');
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
