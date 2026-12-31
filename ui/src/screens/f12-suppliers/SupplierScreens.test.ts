// F12 supplier screens over the real bridge and a fake backend: the requests below are what the Rust
// service receives. Money is in cents.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  backendError,
  backendSupplier,
  backendSupplierCard,
  type FakeBackend,
} from '../../lib/api/bridge/testing';
import type { GlAccount } from '../../lib/api/generated/GlAccount';
import type { SupplierPaymentDetail } from '../../lib/api/generated/SupplierPaymentDetail';
import * as runtime from '../../lib/api/runtime';
import type { Session } from '../../lib/api/types';
import { keys } from '../../lib/keyboard/manager.svelte';
import { session } from '../../lib/session/session.svelte';
import type { Tab } from '../../lib/shell/tabs.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';
import SupplierCardScreen from './SupplierCardScreen.svelte';
import SupplierListScreen from './SupplierListScreen.svelte';
import { SuppliersState } from './suppliers.state.svelte';

vi.mock('../../lib/api/runtime', async () => {
  const { FakeBackend: Fake } = await import('../../lib/api/bridge/testing');
  const { BridgeTransport } = await import('../../lib/api/bridge/BridgeTransport');
  const fake = new Fake();
  return { transport: new BridgeTransport(fake), demo: null, prototypeTools: false, fake };
});
const { openScreen } = vi.hoisted(() => ({ openScreen: vi.fn() }));
vi.mock('../../lib/shell/navigation', () => ({ openScreen }));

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

const account = (over: Partial<GlAccount>): GlAccount => ({
  id: 1,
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
  row_version: 1,
  ...over,
});

const payment = (over: Partial<SupplierPaymentDetail> = {}): SupplierPaymentDetail => ({
  id: 31,
  number: 'SP-000031',
  status: 'POSTED',
  business_date: '2026-12-15',
  supplier_id: 9,
  supplier_name: 'Lanka Spares',
  method: 'CASH',
  amount: 125_050,
  allocated_total: 125_050,
  advance_amount: 0,
  allocations: [],
  printed_count: 0,
  ...over,
});

const LAST = { id: 30, number: 'SP-000030', business_date: '2026-12-10', total: 40_000 };
const FULL = backendSupplier({
  address1: '1 Main St',
  address3: 'Near the bridge',
  mobile: '0771234567',
  phone: '0112345678',
  bank_name: 'BOC',
  row_version: 7,
});

/** A supplier who is owed Rs 1,250.50, with one payment made before. */
function cardBackend(): void {
  backend
    .on('suppliers_card', () =>
      backendSupplierCard({ supplier: FULL, balance: 125_050, last_payment: LAST }),
    )
    .on('ap_open_items', () => ({ items: [], total: 125_050 }))
    .on('ap_ledger', () => ({ supplier_id: 9, supplier_name: 'x', lines: [], balance: 125_050 }))
    .on('ap_ageing', () => ({ as_of: '2026-12-15', rows: [], totals: [0, 0, 0, 0, 0], total: 0 }))
    .on('grn_search', () => ({ rows: [] }))
    .on('tax_settings_get', () => Promise.reject(backendError('FORBIDDEN', 'no')))
    .on('cash_accounts_list', () => ({
      cash_accounts: [
        account_('Old till', 1, false),
        account_('Main till', 2, true),
        account_('Safe', 3, true),
      ],
    }))
    .on('bank_accounts_list', () => ({
      bank_accounts: [
        {
          id: 5,
          name: 'BOC current',
          bank_id: 1,
          bank_name: 'BOC',
          branch: null,
          account_no: '123',
          gl_account_id: 20,
          gl_account_code: '1100',
          next_cheque_no: 1001,
          is_active: true,
          row_version: 1,
        },
      ],
    }))
    .on('print_preview', () => preview('PAYMENT VOUCHER'));
}
const account_ = (name: string, id: number, is_active: boolean) => ({
  id,
  name,
  gl_account_id: 10 + id,
  gl_account_code: '1000',
  is_active,
  row_version: 1,
});

const tab = (name: string, params: Record<string, unknown> = {}): Tab => ({
  id: name,
  screen: name,
  params,
  title: name,
  state: {},
  dirty: false,
  ownerUserId: 1,
});

function signIn(...permissions: string[]): void {
  session.current = { business_date: '2026-12-15', permissions } as unknown as Session;
}

async function openCard() {
  const user = userEvent.setup();
  render(SupplierCardScreen, { tab: tab('suppliers.card', { id: 9 }) });
  await screen.findByRole('heading', { name: /Lanka Spares/ });
  return user;
}
const dialog = (name: string) => screen.findByRole('dialog', { name });
const noDialog = (name: string) =>
  waitFor(() => expect(screen.queryByRole('dialog', { name })).toBeNull());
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
  openScreen.mockReset();
  signIn('payables.*', 'suppliers.*');
  cardBackend();
});

describe('supplier payment (F12-FR-020..023)', () => {
  it('f12_fr_020 pays the balance in cash from the first active cash account, oldest first', async () => {
    backend.on('supplier_payment_post', () => ({ payment: payment(), warnings: [] }));
    const user = await openCard();
    expect(screen.getAllByText(/1,250\.50/).length).toBeGreaterThan(0);
    await user.keyboard('{Alt>}p{/Alt}');
    const box = await dialog('Pay supplier');
    expect(within(box).getByLabelText('From cash account')).toHaveDisplayValue('Main till');
    expect(within(box).queryByLabelText('From bank account')).toBeNull();
    await user.keyboard('{F5}');

    await waitFor(() => expect(backend.count('supplier_payment_post')).toBe(1));
    expect(backend.requestsFor('supplier_payment_post')).toEqual([
      {
        client_request_id: expect.stringMatching(/.+/),
        supplier_id: 9,
        business_date: '2026-12-15',
        method: 'CASH',
        amount: 125_050,
        cash_account_id: 2,
        allocations: [],
        auto_allocate: true,
        confirm_advance: false,
        acknowledged_warnings: [],
      },
    ]);
    // The voucher of the new payment is shown and the balances are read again.
    await dialog('SP-000031');
    expect(backend.requestsFor('print_preview')).toEqual([previewed('SUPPLIER_PAYMENT', 31)]);
    // Posting shows the voucher; only F8 there prints it.
    expect(backend.count('print_document')).toBe(0);
    expect(backend.count('suppliers_card')).toBe(2);
    expect(toastText()).toContain('SP-000031');
  });

  it('f12_ac_002 a cheque names the bank account and the cheque, never the cash account', async () => {
    backend.on('supplier_payment_post', () => ({
      payment: payment({ method: 'CHEQUE' }),
      warnings: [],
    }));
    const user = await openCard();
    await user.keyboard('{Alt>}p{/Alt}');
    const box = await dialog('Pay supplier');
    await user.clear(within(box).getByLabelText('Amount'));
    await user.type(within(box).getByLabelText('Amount'), '300.05');
    await user.selectOptions(within(box).getByLabelText('Pay by'), 'CHEQUE');
    const date = within(box).getByLabelText('Cheque date');
    await user.clear(date);
    // A post-dated cheque is allowed (F11-FR-008).
    await user.type(date, '15-01-2027');
    await user.type(within(box).getByLabelText('Cheque no.'), ' 000123 ');
    await user.keyboard('{F5}');

    await waitFor(() => expect(backend.count('supplier_payment_post')).toBe(1));
    const [req] = backend.requestsFor('supplier_payment_post') as Record<string, unknown>[];
    expect(req).toMatchObject({
      method: 'CHEQUE',
      amount: 30_005,
      bank_account_id: 5,
      cheque: { cheque_no: '000123', cheque_date: '2027-01-15' },
    });
    expect(req).not.toHaveProperty('cash_account_id');
  });

  it('a bank transfer sends no cheque', async () => {
    backend.on('supplier_payment_post', () => ({ payment: payment(), warnings: [] }));
    const user = await openCard();
    await user.keyboard('{Alt>}p{/Alt}');
    const box = await dialog('Pay supplier');
    await user.selectOptions(within(box).getByLabelText('Pay by'), 'BANK_TRANSFER');
    await user.keyboard('{F5}');

    await waitFor(() => expect(backend.count('supplier_payment_post')).toBe(1));
    const [req] = backend.requestsFor('supplier_payment_post') as Record<string, unknown>[];
    expect(req).toMatchObject({ method: 'BANK_TRANSFER', bank_account_id: 5 });
    expect(req).not.toHaveProperty('cheque');
    expect(req).not.toHaveProperty('cash_account_id');
  });

  it('f12_fr_021 paying more than is owed waits for the user, then sends the same request id', async () => {
    backend.on('supplier_payment_post', (req) => {
      if (req.acknowledged_warnings.includes('overpayment'))
        return { payment: payment({ amount: req.amount }), warnings: [] };
      throw backendError('VALIDATION', 'Please acknowledge the warnings', {
        warnings: [
          {
            code: 'OVERPAYMENT',
            key: 'overpayment',
            message:
              'The payment is more than the supplier is owed (1250.50); the rest is an advance',
            details: { balance: 125_050, advance: 74_950 },
          },
        ],
      });
    });
    const user = await openCard();
    await user.keyboard('{Alt>}p{/Alt}');
    const box = await dialog('Pay supplier');
    await user.clear(within(box).getByLabelText('Amount'));
    await user.type(within(box).getByLabelText('Amount'), '2000');
    await user.keyboard('{F5}');
    await within(box).findByText(
      /more than the supplier is owed \(1250\.50\); the rest is an advance/,
    );
    expect(toasts.items).toEqual([]);

    await user.keyboard('{Control>}{Enter}{/Control}');
    await noDialog('Pay supplier');
    const [first, second] = backend.requestsFor('supplier_payment_post') as Record<
      string,
      unknown
    >[];
    expect(first).toMatchObject({ amount: 200_000, acknowledged_warnings: [] });
    expect(second).toEqual({ ...first, acknowledged_warnings: ['overpayment'] });
  });

  it('the overpayment warning must show the advance as money, not in cents', async () => {
    backend.on('supplier_payment_post', () => {
      throw backendError('VALIDATION', 'Please acknowledge the warnings', {
        warnings: [
          {
            code: 'OVERPAYMENT',
            key: 'overpayment',
            message: 'More than owed',
            details: { balance: 125_050, advance: 74_950 },
          },
        ],
      });
    });
    const user = await openCard();
    await user.keyboard('{Alt>}p{/Alt}');
    const box = await dialog('Pay supplier');
    await user.keyboard('{F5}');
    await within(box).findByText('More than owed');
    expect(box).toHaveTextContent('749.50');
  });

  it('shows a refused account at its field and keeps the payment open', async () => {
    backend.on('supplier_payment_post', () => {
      throw backendError('VALIDATION', 'The payment cannot be posted yet', {
        errors: [
          { field: 'cash_account_id', code: 'INACTIVE', message: 'Choose an active cash account' },
        ],
      });
    });
    const user = await openCard();
    await user.keyboard('{Alt>}p{/Alt}');
    await dialog('Pay supplier');
    await user.keyboard('{F5}');
    const text = await screen.findByText('Choose an active cash account');
    expect(text.closest('[data-field]')).toHaveAttribute('data-field', 'cash_account_id');
  });

  it('a user without the payment permission cannot open the payment', async () => {
    signIn('payables.adjust');
    const user = await openCard();
    expect(screen.queryByRole('button', { name: /^Pay/ })).toBeNull();
    await user.keyboard('{Alt>}p{/Alt}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(toasts.items).toHaveLength(1);
  });

  it('f12_fr_023 reverses the last payment with a reason and reads the card again', async () => {
    backend.on('supplier_payment_reverse', () => payment({ id: 30, status: 'REVERSED' }));
    const user = await openCard();
    await user.click(screen.getByRole('button', { name: 'Reverse' }));
    const box = await dialog('Reverse the last payment');
    expect(box).toHaveTextContent('SP-000030');
    expect(box).toHaveTextContent('400.00');
    await user.keyboard('{F5}');
    expect(backend.count('supplier_payment_reverse')).toBe(0);
    await user.type(within(box).getByLabelText('Reason'), 'Wrong supplier');
    await user.keyboard('{F5}');

    await noDialog('Reverse the last payment');
    expect(backend.requestsFor('supplier_payment_reverse')).toEqual([
      { payment_id: 30, reason: 'Wrong supplier' },
    ]);
    expect(backend.count('suppliers_card')).toBe(2);
  });

  it('a reversal the backend refuses stays open with the message', async () => {
    backend.on('supplier_payment_reverse', () => {
      throw backendError('CONFLICT', 'The cheque of this payment has cleared');
    });
    const user = await openCard();
    await user.click(screen.getByRole('button', { name: 'Reverse' }));
    await dialog('Reverse the last payment');
    await user.keyboard('Mistake{F5}');
    expect(await screen.findByText('The cheque of this payment has cleared')).toBeInTheDocument();
    expect(toasts.items).toEqual([]);
  });

  it('f12_fr_022 prints the last payment', async () => {
    const user = await openCard();
    await user.click(screen.getByRole('button', { name: 'Print' }));
    expect(await dialog('SP-000030')).toHaveTextContent('PAYMENT VOUCHER');
    expect(backend.requestsFor('print_preview')).toEqual([previewed('SUPPLIER_PAYMENT', 30)]);
  });
});

describe('supplier bill (F12-FR-010, F12-FR-012)', () => {
  beforeEach(() => {
    backend.on('gl_accounts_list', () => ({
      accounts: [
        account({ id: 1 }),
        account({ id: 2, code: '2100', name: 'Payables', is_control: true }),
        account({ id: 3, code: '1000', name: 'Till', is_cash: true }),
        account({ id: 4, code: '1100', name: 'Bank', is_bank: true }),
        account({ id: 5, code: '6990', name: 'Old', is_active: false }),
        account({ id: 6, code: '3900', name: 'Opening balance equity', type: 'EQUITY' }),
      ],
    }));
  });

  async function fill(user: ReturnType<typeof userEvent.setup>) {
    await user.keyboard('{Alt>}b{/Alt}');
    const box = await dialog('Supplier bill');
    await within(box).findByRole('option', { name: /Rent/ });
    await user.type(within(box).getByRole('textbox', { name: /invoice/i }), ' R-77 ');
    await user.type(within(box).getByLabelText('Amount'), '15,000.75');
    await user.type(within(box).getByLabelText('Description'), 'December rent');
    await user.selectOptions(within(box).getByRole('combobox'), '1');
    return box;
  }

  it('f12_fr_010 posts one line to the chosen account and leaves the due date to the terms', async () => {
    backend.on('supplier_bill_post', (req) => ({
      bill: {
        id: 8,
        number: 'SB-000008',
        business_date: '2026-12-15',
        due_date: '2027-01-14',
        supplier_id: 9,
        supplier_name: 'Lanka Spares',
        supplier_invoice_no: req.supplier_invoice_no,
        total: 1_500_075,
        lines: [],
      },
      warnings: [],
    }));
    const user = await openCard();
    const box = await fill(user);
    // Only accounts the backend takes on a bill line.
    expect(
      within(box)
        .getAllByRole('option')
        .slice(1)
        .map((o) => o.textContent),
    ).toEqual(['6100 · Rent', '3900 · Opening balance equity']);
    await user.keyboard('{F5}');

    await noDialog('Supplier bill');
    expect(backend.requestsFor('supplier_bill_post')).toEqual([
      {
        client_request_id: expect.stringMatching(/.+/),
        supplier_id: 9,
        supplier_invoice_no: 'R-77',
        business_date: '2026-12-15',
        lines: [{ description: 'December rent', gl_account_id: 1, amount: 1_500_075 }],
        acknowledged_warnings: [],
      },
    ]);
    expect(backend.count('suppliers_card')).toBe(2);
  });

  it('f12_fr_012 a repeated supplier invoice number is a warning the user must accept', async () => {
    backend.on('supplier_bill_post', () => {
      throw backendError('VALIDATION', 'Please acknowledge the warnings', {
        warnings: [
          {
            code: 'DUPLICATE_SUPPLIER_INVOICE',
            key: 'duplicate_supplier_invoice',
            message: 'Supplier invoice R-77 is already recorded',
            details: { bill: 'SB-000001' },
          },
        ],
      });
    });
    const user = await openCard();
    await fill(user);
    await user.keyboard('{F5}');
    await screen.findByText('Supplier invoice R-77 is already recorded');
    expect(backend.count('supplier_bill_post')).toBe(1);
    await user.keyboard('{Control>}{Enter}{/Control}');
    await waitFor(() => expect(backend.count('supplier_bill_post')).toBe(2));
    const [first, second] = backend.requestsFor('supplier_bill_post') as Record<string, unknown>[];
    expect(second).toEqual({
      ...first,
      acknowledged_warnings: ['duplicate_supplier_invoice'],
    });
  });
});

describe('supplier master record (F12-FR-001, F12-FR-003)', () => {
  it('edit sends the row version and clears a field that was emptied', async () => {
    backend.on('suppliers_update', () => ({ supplier: FULL, warnings: [] }));
    const user = await openCard();
    await user.keyboard('{Alt>}e{/Alt}');
    const box = await dialog('Edit supplier');
    expect(within(box).getByDisplayValue('SUP-009')).toBeDisabled();
    await user.clear(within(box).getByLabelText('Mobile'));
    await user.keyboard('{F5}');

    await noDialog('Edit supplier');
    expect(backend.requestsFor('suppliers_update')).toEqual([
      {
        id: 9,
        name: 'Lanka Spares',
        address1: '1 Main St',
        address2: '',
        city: 'Colombo',
        contact_person: '',
        mobile: '',
        phone: '0112345678',
        email: '',
        bank_name: 'BOC',
        bank_account_no: '',
        notes: '',
        terms_days: 30,
        is_active: true,
        row_version: 7,
        acknowledged_warnings: [],
      },
    ]);
  });

  it('a new supplier leaves empty fields out, accepts the phone warning once and opens the card', async () => {
    backend
      .on('suppliers_search', () => ({ suppliers: [] }))
      .on('ap_balances', () => ({ rows: [], total: 0 }))
      .on('suppliers_create', (req) => {
        if (req.acknowledged_warnings.length > 0)
          return {
            supplier: backendSupplier({ id: 12, code: 'NEW-1', name: 'New One' }),
            warnings: [],
          };
        throw backendError('VALIDATION', 'Please acknowledge the warnings', {
          warnings: [
            {
              code: 'DUPLICATE_SUPPLIER',
              key: 'DUPLICATE_SUPPLIER',
              message: 'Another supplier already uses this phone number or name',
              details: { existing_supplier_id: 3 },
            },
          ],
        });
      });
    const user = userEvent.setup();
    render(SupplierListScreen, { tab: tab('suppliers.list') });
    await waitFor(() => expect(backend.count('suppliers_search')).toBe(1));
    await user.keyboard('{Insert}');
    const box = await dialog('New supplier');
    await user.keyboard('new-1{Enter}New One');
    await user.type(within(box).getByLabelText('Phone'), '0112345678');
    await user.keyboard('{F5}');
    await within(box).findByText(/already uses this phone/);
    await user.keyboard('{Control>}{Enter}{/Control}');

    await noDialog('New supplier');
    const [first, second] = backend.requestsFor('suppliers_create') as Record<string, unknown>[];
    expect(first).toEqual({
      client_request_id: expect.stringMatching(/.+/),
      code: 'NEW-1',
      name: 'New One',
      phone: '0112345678',
      terms_days: 30,
      acknowledged_warnings: [],
    });
    expect(second).toEqual({ ...first, acknowledged_warnings: ['DUPLICATE_SUPPLIER'] });
    expect(openScreen).toHaveBeenCalledWith('suppliers.card', { id: 12 }, 'NEW-1 · New One');
  });
});

describe('supplier list balances (ap_balances)', () => {
  beforeEach(() => {
    backend
      .on('suppliers_search', () => ({ suppliers: [backendSupplier()] }))
      .on('ap_balances', () => ({
        rows: [{ supplier_id: 9, supplier_name: 'Lanka Spares', balance: 125_050 }],
        total: 125_050,
      }));
  });

  it('shows what is owed whichever answer comes first', async () => {
    const list = new SuppliersState({});
    await list.run();
    expect(list.rows[0]!.balance).toBe(0);
    await list.loadBalances();
    expect(list.rows[0]!.balance).toBe(125_050);
    expect(backend.requestsFor('ap_balances')).toEqual([{ include_zero: false }]);

    const other = new SuppliersState({});
    await other.loadBalances();
    await other.run();
    expect(other.rows[0]!.balance).toBe(125_050);
  });

  it('without the payables permission the list still opens', async () => {
    backend.on('ap_balances', () => {
      throw backendError('FORBIDDEN', 'No access');
    });
    const list = new SuppliersState({});
    await Promise.all([list.run(), list.loadBalances()]);
    expect(list.rows).toHaveLength(1);
    expect(list.error).toBe('');
  });

  it('a supplier who was paid in full must show zero after a refresh', async () => {
    const list = new SuppliersState({});
    await list.run();
    await list.loadBalances();
    // The balance is now zero, so ap_balances has no row for the supplier.
    backend.on('ap_balances', () => ({ rows: [], total: 0 }));
    await list.run();
    await list.loadBalances();
    expect(list.rows[0]!.balance).toBe(0);
  });
});
