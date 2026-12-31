// F16 recurring vouchers over the real bridge and a fake backend: request ids and the voucher preview.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { FakeBackend } from '../../lib/api/bridge/testing';
import type { RecurringInstance } from '../../lib/api/generated/RecurringInstance';
import * as runtime from '../../lib/api/runtime';
import type { Session } from '../../lib/api/types';
import { keys } from '../../lib/keyboard/manager.svelte';
import { session } from '../../lib/session/session.svelte';
import RecurringScreen from './RecurringScreen.svelte';

vi.mock('../../lib/api/runtime', async () => {
  const { FakeBackend: Fake } = await import('../../lib/api/bridge/testing');
  const { BridgeTransport } = await import('../../lib/api/bridge/BridgeTransport');
  const fake = new Fake();
  return { transport: new BridgeTransport(fake), demo: null, prototypeTools: false, fake };
});

const backend = (runtime as unknown as { fake: FakeBackend }).fake;
const due = (over: Partial<RecurringInstance> = {}): RecurringInstance => ({
  id: 5,
  template_id: 1,
  template_code: 'RENT',
  template_name: 'Shop rent',
  period: '2026-12',
  due_date: '2026-12-01',
  status: 'DRAFT',
  total: 2_500_000,
  ...over,
});

let rows: RecurringInstance[] = [];
let detach: () => void;
beforeAll(() => (detach = keys.attach(window)));
afterAll(() => {
  detach();
  session.current = null;
});
beforeEach(() => {
  backend.calls.length = 0;
  rows = [due()];
  session.current = {
    business_date: '2026-12-15',
    permissions: ['gl.*'],
  } as unknown as Session;
  backend
    .on('recurring_templates_list', () => ({ templates: [] }))
    .on('recurring_instances_list', () => ({ instances: rows }))
    .on('gl_accounts_list', () => ({ accounts: [] }))
    .on('cash_accounts_list', () => ({ cash_accounts: [] }))
    .on('bank_accounts_list', () => ({ bank_accounts: [] }));
});

async function open() {
  const user = userEvent.setup();
  render(RecurringScreen, {
    tab: {
      id: 'r',
      screen: 'accounts.recurring',
      params: {},
      title: 'r',
      state: {},
      dirty: false,
      ownerUserId: 1,
    },
  });
  await screen.findByText(/Shop rent/);
  return user;
}

describe('recurring vouchers', () => {
  it('a post without an answer is sent again with the same id; the next month gets its own', async () => {
    let lost = true;
    backend.on('recurring_instance_post', (req) => {
      if (lost) {
        lost = false;
        throw new Error('connection lost');
      }
      rows = [due({ id: 6, period: '2027-01' })];
      return due({ id: req.instance_id, status: 'POSTED', voucher_number: 'PV-000009' });
    });
    const user = await open();
    await user.keyboard('{F7}');
    await screen.findByRole('alert');
    await user.keyboard('{F7}');
    await screen.findByText(/PV-000009/);
    await user.keyboard('{F7}');
    await waitFor(() => expect(backend.count('recurring_instance_post')).toBe(3));

    const [first, second, third] = backend.requestsFor('recurring_instance_post') as {
      client_request_id: string;
      instance_id: number;
    }[];
    expect(second).toEqual(first);
    expect(third!.instance_id).toBe(6);
    expect(third!.client_request_id).not.toBe(first!.client_request_id);
  });

  it('f16_fr_020 F9 shows the voucher without printing it; F8 there prints it once', async () => {
    rows = [due({ status: 'POSTED', gl_voucher_id: 88, voucher_number: 'PV-000008' })];
    backend
      .on('print_preview', () => ({
        doc_type: 'GL_VOUCHER',
        template_id: 1,
        format: 'TEXT',
        content: 'PAYMENT VOUCHER PV-000008',
        pages: 1,
        is_reprint: false,
        copy_no: 1,
      }))
      .on('gl_voucher_print', () => ({ content: 'PAYMENT VOUCHER PV-000008', copy_no: 1 }));
    const user = await open();
    await user.keyboard('{F9}');
    const box = await screen.findByRole('dialog');
    expect(within(box).getByText(/PAYMENT VOUCHER PV-000008/)).toBeInTheDocument();
    expect(backend.requestsFor('print_preview')).toEqual([
      { doc_type: 'GL_VOUCHER', source: 'DOCUMENT', doc_id: 88, printer_kind: 'DOT_MATRIX' },
    ]);
    expect(backend.count('gl_voucher_print')).toBe(0);

    await user.keyboard('{F8}');
    await waitFor(() => expect(backend.count('gl_voucher_print')).toBe(1));
  });
});
