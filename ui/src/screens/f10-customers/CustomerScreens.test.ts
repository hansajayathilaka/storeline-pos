// F10 customer card and list over the real bridge and a fake backend: the last receipt (print,
// reverse), deactivation and the balances. Money is in cents.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  backendCustomer,
  backendCustomerCard,
  backendError,
  backendReceipt,
  type FakeBackend,
} from '../../lib/api/bridge/testing';
import type { ArBalanceRow } from '../../lib/api/generated/ArBalanceRow';
import * as runtime from '../../lib/api/runtime';
import type { Session } from '../../lib/api/types';
import Confirm from '../../lib/components/Confirm.svelte';
import { keys } from '../../lib/keyboard/manager.svelte';
import { session } from '../../lib/session/session.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';
import CustomerCardScreen from './CustomerCardScreen.svelte';
import { CustomersState } from './customers.state.svelte';

vi.mock('../../lib/api/runtime', async () => {
  const { FakeBackend: Fake } = await import('../../lib/api/bridge/testing');
  const { BridgeTransport } = await import('../../lib/api/bridge/BridgeTransport');
  const fake = new Fake();
  return { transport: new BridgeTransport(fake), demo: null, prototypeTools: false, fake };
});
vi.mock('../../lib/shell/navigation', () => ({ openScreen: vi.fn() }));

const backend = (runtime as unknown as { fake: FakeBackend }).fake;

/** `print_preview` answers with the text; it sends nothing to a printer and counts no copy. */
const preview = (content: string) =>
  ({
    doc_type: 'RECEIPT',
    template_id: 1,
    format: 'TEXT',
    content,
    pages: 1,
    is_reprint: false,
    copy_no: 1,
  }) as const;
const previewed = (doc_type: string, doc_id: number) => ({
  doc_type,
  source: 'DOCUMENT',
  doc_id,
  printer_kind: 'DOT_MATRIX',
});
const customer = backendCustomer({ id: 11, name: 'Nimal Fernando' });

function signIn(...permissions: string[]): void {
  session.current = { business_date: '2026-12-15', permissions } as unknown as Session;
}

async function openCard() {
  const user = userEvent.setup();
  render(Confirm);
  render(CustomerCardScreen, {
    tab: {
      id: 'c',
      screen: 'customers.card',
      params: { id: 11 },
      title: 'c',
      state: {},
      dirty: false,
      ownerUserId: 1,
    },
  });
  await screen.findByRole('heading', { name: /Nimal Fernando/ });
  return user;
}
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
  signIn('receivables.*', 'customers.*');
  backend
    .on('customers_card', () =>
      backendCustomerCard({
        customer,
        balance: 125_050,
        overdue: 25_000,
        last_receipt: {
          id: 55,
          number: 'RC-000055',
          business_date: '2026-12-01',
          total: 60_000,
        },
      }),
    )
    .on('ar_open_items', () => ({ items: [], total: 0 }) as never)
    .on('ar_ledger', () => ({ opening_balance: 0, lines: [], closing_balance: 0 }) as never)
    .on('tax_settings_get', () => Promise.reject(backendError('FORBIDDEN', 'no')))
    .on('print_preview', () => preview('RECEIPT RC-000055'))
    .on('receipt_reverse', () => backendReceipt({ id: 55 }));
});

describe('customer card: the last receipt', () => {
  it('f10_fr_024 prints the last receipt by its id', async () => {
    const user = await openCard();
    await user.click(screen.getByRole('button', { name: 'Print' }));
    expect(await screen.findByRole('dialog', { name: 'RC-000055' })).toHaveTextContent(
      'RECEIPT RC-000055',
    );
    expect(backend.requestsFor('print_preview')).toEqual([previewed('RECEIPT', 55)]);
    expect(backend.count('print_document')).toBe(0);
  });

  it('a print that fails is said, and no empty preview opens', async () => {
    backend.on('print_preview', () => {
      throw backendError('PRINT_FAILED', 'Check the printer and try again');
    });
    const user = await openCard();
    await user.click(screen.getByRole('button', { name: 'Print' }));
    await waitFor(() => expect(toastText()).toContain('Check the printer'));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('a receipt amount that cannot be read or was cleared is never posted', async () => {
    const user = await openCard();
    await user.keyboard('{Alt>}r{/Alt}');
    const box = await screen.findByRole('dialog', { name: /[Rr]eceipt/ });
    const amount = within(box).getByLabelText('Amount');
    await user.clear(amount);
    await user.type(amount, '12x50{Enter}');
    expect(within(box).getByText('Check the number')).toBeInTheDocument();
    await user.click(within(box).getByRole('button', { name: /Save receipt|Post/ }));
    expect(amount).toHaveFocus();
    await user.clear(amount);
    await user.keyboard('{Enter}');
    expect(within(box).getByText('Enter a value')).toBeInTheDocument();
    expect(amount).toHaveFocus();
    expect(backend.count('receipt_post')).toBe(0);
  });

  it('f10_fr_026 reverses it with a reason and reads the card again', async () => {
    const user = await openCard();
    await user.click(screen.getByRole('button', { name: 'Reverse' }));
    const box = await screen.findByRole('dialog', { name: 'Reverse the last receipt' });
    expect(box).toHaveTextContent('RC-000055');
    expect(box).toHaveTextContent('600.00');
    await user.keyboard('Wrong customer{F5}');

    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(backend.requestsFor('receipt_reverse')).toEqual([
      { receipt_id: 55, reason: 'Wrong customer' },
    ]);
    expect(backend.count('customers_card')).toBe(2);
  });

  it('f10_ac_005 a receipt with a deposited cheque stays, with the reason on screen', async () => {
    backend.on('receipt_reverse', () => {
      throw backendError('CONFLICT', 'A cheque of this receipt has been deposited');
    });
    const user = await openCard();
    await user.click(screen.getByRole('button', { name: 'Reverse' }));
    await screen.findByRole('dialog', { name: 'Reverse the last receipt' });
    await user.keyboard('Mistake{F5}');
    expect(
      await screen.findByText('A cheque of this receipt has been deposited'),
    ).toBeInTheDocument();
    expect(toasts.items).toEqual([]);
    expect(backend.count('customers_card')).toBe(1);
  });

  it('reversing needs its own permission', async () => {
    signIn('receivables.receipt');
    await openCard();
    expect(screen.getByRole('button', { name: 'Print' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Reverse' })).toBeNull();
  });
});

describe('customer card: deactivate (F10-FR-005)', () => {
  async function askToDeactivate() {
    const user = await openCard();
    await user.keyboard('{Alt>}e{/Alt}');
    const edit = await screen.findByRole('dialog', { name: 'Edit customer' });
    await user.click(within(edit).getByRole('button', { name: 'Deactivate' }));
    await screen.findByRole('dialog', { name: 'Deactivate customer' });
    return user;
  }

  it('asks first; No changes nothing', async () => {
    const user = await askToDeactivate();
    await user.keyboard('n');
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: 'Deactivate customer' })).toBeNull(),
    );
    expect(backend.count('customers_deactivate')).toBe(0);
  });

  it('Yes deactivates this customer and closes the form', async () => {
    backend.on('customers_deactivate', () => backendCustomer({ id: 11, is_active: false }));
    const user = await askToDeactivate();
    await user.keyboard('y');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(backend.requestsFor('customers_deactivate')).toEqual([{ id: 11 }]);
    expect(toastText()).toContain('Nimal Fernando is inactive');
  });

  it('a refusal is shown in the form', async () => {
    backend.on('customers_deactivate', () => {
      throw backendError('CONFLICT', 'The customer still owes money');
    });
    const user = await askToDeactivate();
    await user.keyboard('y');
    expect(await screen.findByText('The customer still owes money')).toBeInTheDocument();
    expect(toasts.items).toEqual([]);
  });
});

describe('customer balances (ar_balances)', () => {
  const owes = (over: Partial<ArBalanceRow> = {}): ArBalanceRow => ({
    customer_id: 11,
    customer_code: 'A0011',
    customer_name: 'Nimal Fernando',
    balance: 125_050,
    overdue: 25_000,
    credit_limit: 0,
    on_hold: false,
    ...over,
  });
  const answer = (rows: ArBalanceRow[]) =>
    backend.on('ar_balances', () => ({
      as_of: '2026-12-15',
      rows,
      total: 0,
      control_balance: 0,
    }));
  beforeEach(() => backend.on('customers_search', () => ({ customers: [customer] })));

  it('the card header shows the balance of the card, not of the master record', async () => {
    await openCard();
    expect(screen.getAllByText(/1,250\.50/).length).toBeGreaterThan(0);
  });

  it('the list shows balance and overdue whichever answer comes first', async () => {
    answer([owes()]);
    const list = new CustomersState({});
    await list.run();
    await list.loadBalances();
    expect(list.rows[0]).toMatchObject({ balance: 125_050, overdue: 25_000 });

    const other = new CustomersState({});
    await other.loadBalances();
    await other.run();
    expect(other.rows[0]).toMatchObject({ balance: 125_050, overdue: 25_000 });
  });

  it('a customer who has paid in full must show zero after a refresh', async () => {
    answer([owes()]);
    const list = new CustomersState({});
    await list.run();
    await list.loadBalances();
    // ar_balances leaves out customers whose balance is zero.
    answer([]);
    await list.run();
    await list.loadBalances();
    expect(list.rows[0]).toMatchObject({ balance: 0, overdue: 0 });
  });
});
