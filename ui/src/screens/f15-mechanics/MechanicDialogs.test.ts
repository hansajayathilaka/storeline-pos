// F15 mechanic record and commission schemes, over the real bridge and a fake backend.
// Rates are basis points, amounts are cents.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { backendError, backendMechanic, type FakeBackend } from '../../lib/api/bridge/testing';
import type { CommissionScheme } from '../../lib/api/generated/CommissionScheme';
import * as runtime from '../../lib/api/runtime';
import type { Mechanic } from '../../lib/api/types';
import { keys } from '../../lib/keyboard/manager.svelte';
import MechanicDialog from './MechanicDialog.svelte';
import SchemesDialog from './SchemesDialog.svelte';

vi.mock('../../lib/api/runtime', async () => {
  const { FakeBackend: Fake } = await import('../../lib/api/bridge/testing');
  const { BridgeTransport } = await import('../../lib/api/bridge/BridgeTransport');
  const fake = new Fake();
  return { transport: new BridgeTransport(fake), demo: null, prototypeTools: false, fake };
});

const backend = (runtime as unknown as { fake: FakeBackend }).fake;

const scheme = (over: Partial<CommissionScheme> = {}): CommissionScheme => ({
  id: 1,
  name: 'Standard',
  scheme_type: 'FLAT',
  base: 'SALES',
  include_non_stock: false,
  payable_on: 'POSTING',
  default_rate_bp: 250,
  is_active: true,
  row_version: 4,
  rules: [],
  tiers: [],
  mechanic_count: 1,
  ...over,
});
const TIERED = scheme({
  id: 2,
  name: 'Bands',
  scheme_type: 'TIERED',
  default_rate_bp: 0,
  tiers: [
    { from_amount: 0, to_amount: 10_000_000, rate_bp: 200, fixed_amount: 0 },
    { from_amount: 10_000_000, to_amount: null, rate_bp: 300, fixed_amount: 50_000 },
  ],
});
const RULES = scheme({
  id: 3,
  name: 'By part',
  scheme_type: 'CATEGORY',
  rules: [{ id: 9, category_id: 4, make_id: null, item_id: null, rate_bp: 500, fixed_amount: 0 }],
});

const MECHANIC: Mechanic = {
  id: 21,
  code: 'MEC-021',
  name: 'Sunil',
  garage_name: 'Sunil Motors',
  mobile: '0771234567',
  commission_bp: 250,
  is_active: true,
  scheme_id: 1,
  row_version: 6,
};

let detach: () => void;
beforeAll(() => (detach = keys.attach(window)));
afterAll(() => detach());
beforeEach(() => {
  backend.calls.length = 0;
  backend
    .on('commission_schemes_list', (req) => ({
      schemes: req.include_inactive
        ? [scheme(), TIERED, RULES]
        : [scheme(), TIERED, RULES].filter((s) => s.is_active),
    }))
    .on('mechanics_update', () => backendMechanic())
    .on('mechanics_create', () => backendMechanic());
});

describe('mechanic record (F15-FR-001)', () => {
  function open(mechanic?: Mechanic) {
    const onsaved = vi.fn();
    render(MechanicDialog, { ...(mechanic ? { mechanic } : {}), onsaved, onclose: vi.fn() });
    return { user: userEvent.setup(), onsaved };
  }

  it('f15_fr_001 an edit sends the row version, the scheme and the cleared fields', async () => {
    const { user, onsaved } = open(MECHANIC);
    await screen.findByRole('option', { name: /Standard/ });
    const select = screen.getByRole('combobox');
    await waitFor(() => expect(select).toHaveValue('1'));
    expect(screen.getByDisplayValue('MEC-021')).toBeDisabled();
    // The backend cannot take a scheme off, so that is not offered.
    expect(within(select).queryByRole('option', { name: 'No commission' })).toBeNull();

    await user.clear(screen.getByDisplayValue('Sunil Motors'));
    await user.selectOptions(select, '2');
    await user.keyboard('{F5}');
    await waitFor(() => expect(onsaved).toHaveBeenCalledOnce());
    expect(backend.requestsFor('mechanics_update')).toEqual([
      {
        id: 21,
        name: 'Sunil',
        garage_name: '',
        mobile: '0771234567',
        scheme_id: 2,
        is_active: true,
        row_version: 6,
      },
    ]);
  });

  it('a new mechanic can have a scheme from the start', async () => {
    const { user, onsaved } = open();
    await screen.findByRole('option', { name: 'Bands' });
    await user.keyboard('m-7{Enter}Kamal');
    await user.selectOptions(screen.getByRole('combobox'), '1');
    await user.keyboard('{F5}');
    await waitFor(() => expect(onsaved).toHaveBeenCalledOnce());
    expect(backend.requestsFor('mechanics_create')).toEqual([
      {
        client_request_id: expect.stringMatching(/.+/),
        code: 'M-7',
        name: 'Kamal',
        scheme_id: 1,
      },
    ]);
  });

  it('a mechanic whose scheme was switched off must still be editable', async () => {
    // As sl-app `check_scheme`: a scheme sent in the request must be active.
    backend
      .on('commission_schemes_list', () => ({ schemes: [TIERED] }))
      .on('mechanics_update', (req) => {
        if (req.scheme_id === 1)
          throw backendError('VALIDATION', 'This commission scheme is inactive', {
            errors: [
              {
                field: 'scheme_id',
                code: 'INACTIVE',
                message: 'This commission scheme is inactive',
              },
            ],
          });
        return backendMechanic();
      });
    const { user, onsaved } = open(MECHANIC);
    await screen.findByRole('option', { name: 'Bands' });
    const mobile = screen.getByDisplayValue('0771234567');
    await user.clear(mobile);
    await user.type(mobile, '0719999999');
    await user.keyboard('{F5}');
    await waitFor(() => expect(onsaved).toHaveBeenCalledOnce());
  });
});

describe('commission schemes (F15-FR-021, F15-FR-022)', () => {
  async function open(canEdit = true) {
    render(SchemesDialog, { canEdit, onclose: vi.fn() });
    await screen.findByRole('row', { name: /Bands/ });
    return userEvent.setup();
  }
  async function edit(name: RegExp) {
    const user = await open();
    await user.click(
      within(screen.getByRole('row', { name })).getByRole('button', { name: 'Edit' }),
    );
    await screen.findByRole('dialog', { name: 'Edit scheme' });
    return user;
  }

  it('f15_fr_021 a new flat scheme sends its rate in basis points', async () => {
    backend.on('commission_schemes_create', () => scheme({ id: 5 }));
    const user = await open();
    await user.keyboard('{Insert}');
    const box = await screen.findByRole('dialog', { name: 'New scheme' });
    await user.keyboard('Garage');
    await user.clear(within(box).getByLabelText('Rate'));
    await user.type(within(box).getByLabelText('Rate'), '7.25');
    await user.keyboard('{F5}');
    await screen.findByRole('dialog', { name: 'Commission schemes' });
    expect(backend.requestsFor('commission_schemes_create')).toEqual([
      {
        client_request_id: expect.stringMatching(/.+/),
        name: 'Garage',
        scheme_type: 'FLAT',
        base: 'SALES',
        include_non_stock: false,
        // F15-FR-024: at full payment unless the scheme says otherwise.
        payable_on: 'FULL_PAYMENT',
        default_rate_bp: 725,
        rules: [],
        tiers: [],
      },
    ]);
    expect(backend.count('commission_schemes_list')).toBe(2);
  });

  it('f15_fr_022 renaming a tiered scheme keeps its bands to the cent', async () => {
    backend.on('commission_schemes_update', () => TIERED);
    const user = await edit(/Bands/);
    expect(screen.queryByLabelText('Rate')).toBeNull();
    await user.clear(screen.getByDisplayValue('Bands'));
    await user.keyboard('Monthly{F5}');
    await screen.findByRole('dialog', { name: 'Commission schemes' });
    expect(backend.requestsFor('commission_schemes_update')).toEqual([
      {
        id: 2,
        name: 'Monthly',
        scheme_type: 'TIERED',
        base: 'SALES',
        include_non_stock: false,
        payable_on: 'POSTING',
        default_rate_bp: 0,
        is_active: true,
        rules: [],
        tiers: [
          { from_amount: 0, to_amount: 10_000_000, rate_bp: 200, fixed_amount: 0 },
          { from_amount: 10_000_000, rate_bp: 300, fixed_amount: 50_000 },
        ],
        row_version: 4,
      },
    ]);
  });

  it('f15_fr_021 a category scheme keeps its rules', async () => {
    backend.on('commission_schemes_update', () => RULES);
    const user = await edit(/By part/);
    await user.keyboard('{F5}');
    await waitFor(() => expect(backend.count('commission_schemes_update')).toBe(1));
    expect(backend.requestsFor('commission_schemes_update')[0]).toMatchObject({
      scheme_type: 'CATEGORY',
      default_rate_bp: 250,
      rules: [{ category_id: 4, rate_bp: 500, fixed_amount: 0 }],
      tiers: [],
    });
  });

  it('without the permission the schemes are read only', async () => {
    const user = await open(false);
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    await user.keyboard('{Insert}');
    expect(screen.queryByRole('dialog', { name: 'New scheme' })).toBeNull();
  });
});
