// F13 goods back to the supplier and GRN reversal, over the real bridge and a fake backend.
// Quantities are thousandths, money is cents.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  backendError,
  backendGrn,
  backendGrnLine,
  backendSession,
  backendSupplier,
  type FakeBackend,
} from '../../lib/api/bridge/testing';
import type { PurchaseReturnDetail } from '../../lib/api/generated/PurchaseReturnDetail';
import type { PurchaseReturnLineDetail } from '../../lib/api/generated/PurchaseReturnLineDetail';
import en from '../../lib/i18n/en.json';
import * as runtime from '../../lib/api/runtime';
import type { Session } from '../../lib/api/types';
import { keys } from '../../lib/keyboard/manager.svelte';
import { session } from '../../lib/session/session.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';
import GrnScreen from './GrnScreen.svelte';

vi.mock('../../lib/api/runtime', async () => {
  const { FakeBackend: Fake } = await import('../../lib/api/bridge/testing');
  const { BridgeTransport } = await import('../../lib/api/bridge/BridgeTransport');
  const fake = new Fake();
  return { transport: new BridgeTransport(fake), demo: null, prototypeTools: false, fake };
});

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
const LINES = [
  backendGrnLine({ id: 101, line_no: 1, item_id: 5, item_code: 'BRK-001', qty: 2000 }),
  backendGrnLine({ id: 102, line_no: 2, item_id: 6, item_code: 'OIL-001', qty: 10_000 }),
];

const draftLine = (id: number, item: number, left: number): PurchaseReturnLineDetail => ({
  id: id + 1000,
  line_no: id - 100,
  grn_line_id: id,
  item_id: item,
  item_code: 'x',
  item_description: 'x',
  unit: 'Nos',
  qty: left,
  returnable_qty: left,
  unit_cost: 13_500,
  value: 27_000,
  stock_movement_id: null,
});
const returnDoc = (over: Partial<PurchaseReturnDetail> = {}): PurchaseReturnDetail => ({
  id: 44,
  number: null,
  status: 'DRAFT',
  business_date: '2026-12-16',
  supplier_id: 3,
  supplier_name: 'Lanka Parts',
  original_grn_id: 7,
  original_grn_number: 'GRN-2026-0007',
  reason: '',
  refund_type: 'PAYABLE',
  notes: null,
  total: 0,
  lines: [draftLine(101, 5, 2000), draftLine(102, 6, 7000)],
  posted_at: null,
  printed_count: 0,
  ...over,
});
const NEGATIVE = {
  code: 'NEGATIVE_STOCK',
  key: 'NEGATIVE_STOCK:6',
  message: 'Not enough stock',
  details: { item_id: 6, on_hand: 0, shortfall: 1500 },
};
const postedAnswer = () => ({
  purchase_return: returnDoc({ number: 'PR-000044', status: 'POSTED' }),
  journal_number: 'JE-1',
  movements: 1,
  warnings: [],
});

function signIn(...permissions: string[]): void {
  session.current = { business_date: '2026-12-16', permissions } as unknown as Session;
}

async function openGrn() {
  const user = userEvent.setup();
  render(GrnScreen, {
    tab: {
      id: 'g',
      screen: 'grn.new',
      params: { id: 7 },
      title: 'g',
      state: {},
      dirty: false,
      ownerUserId: 1,
    },
  });
  await waitFor(() => expect(document.body).toHaveTextContent('GRN-2026-0007'));
  return user;
}

async function openReturn() {
  const user = await openGrn();
  await user.keyboard('{Alt>}r{/Alt}');
  const box = await screen.findByRole('dialog', { name: 'Return goods to the supplier' });
  return { user, box };
}
const qtyOf = (box: HTMLElement, code: string) => within(box).getByLabelText(`Return ${code}`);

let detach: () => void;
beforeAll(() => (detach = keys.attach(window)));
afterAll(() => {
  detach();
  session.current = null;
});
beforeEach(() => {
  backend.calls.length = 0;
  toasts.items = [];
  signIn('stock.*');
  backend
    .on('grn_get', () => backendGrn({ lines: LINES }))
    .on('auth_session', () => backendSession())
    .on('suppliers_get', () => backendSupplier({ id: 3 }))
    .on('tax_settings_get', () => Promise.reject(backendError('FORBIDDEN', 'no')))
    .on('purchase_return_from_grn', () => returnDoc())
    .on('purchase_return_save_draft', () => returnDoc())
    .on('purchase_return_post', postedAnswer)
    .on('print_preview', () => preview('PURCHASE RETURN'));
});

describe('return goods (F13-FR-020)', () => {
  it('f13_ac_005 returns only the lines with a quantity, against their GRN line', async () => {
    const { user, box } = await openReturn();
    await user.type(qtyOf(box, 'OIL-001'), '1.5');
    await user.type(within(box).getByLabelText(/Reason/), ' Leaking ');
    await user.keyboard('{F5}');

    await waitFor(() => expect(backend.count('purchase_return_post')).toBe(1));
    expect(backend.requestsFor('purchase_return_from_grn')).toEqual([
      { client_request_id: expect.stringMatching(/.+/), grn_id: 7 },
    ]);
    expect(backend.requestsFor('purchase_return_save_draft')).toEqual([
      {
        return_id: 44,
        reason: 'Leaking',
        refund_type: 'PAYABLE',
        lines: [{ grn_line_id: 102, item_id: 6, qty: 1500 }],
      },
    ]);
    const [post] = backend.requestsFor('purchase_return_post') as Record<string, unknown>[];
    expect(post).toEqual({
      client_request_id: expect.stringMatching(/.+/),
      return_id: 44,
      acknowledged_warnings: [],
      approval_token: null,
    });
    // Two commands, two ids: the backend keeps ids for all commands in one table.
    const [from] = backend.requestsFor('purchase_return_from_grn') as Record<string, unknown>[];
    expect(post!.client_request_id).not.toBe(from!.client_request_id);

    expect(await screen.findByRole('dialog', { name: 'PR-000044' })).toHaveTextContent(
      'PURCHASE RETURN',
    );
    expect(backend.requestsFor('print_preview')).toEqual([previewed('PURCHASE_RETURN', 44)]);
    expect(backend.count('print_document')).toBe(0);
  });

  it('needs a quantity and a reason before anything is sent', async () => {
    const { user, box } = await openReturn();
    await user.keyboard('{F5}');
    expect(await within(box).findByRole('alert')).toHaveTextContent('Enter the quantity');
    await user.type(qtyOf(box, 'BRK-001'), '1');
    await user.keyboard('{F5}');
    await waitFor(() =>
      expect(within(box).getByRole('alert')).toHaveTextContent('Reason is required'),
    );
    expect(backend.count('purchase_return_from_grn')).toBe(0);
  });

  it('more than can still be returned is refused, naming the item and what is left', async () => {
    const { user, box } = await openReturn();
    await user.type(qtyOf(box, 'OIL-001'), '8');
    await user.type(within(box).getByLabelText(/Reason/), 'Wrong part');
    await user.keyboard('{F5}');
    await waitFor(() => expect(within(box).getByRole('alert')).toHaveTextContent('Only 7 of OIL'));
    expect(backend.count('purchase_return_save_draft')).toBe(0);
    expect(backend.count('purchase_return_post')).toBe(0);
  });

  it('f05_fr_003 negative stock waits for the user, then posts the same return', async () => {
    backend.on('purchase_return_post', (req) => {
      if (req.acknowledged_warnings.includes(NEGATIVE.key)) return postedAnswer();
      throw backendError('VALIDATION', 'Please acknowledge the warnings', { warnings: [NEGATIVE] });
    });
    const { user, box } = await openReturn();
    await user.type(qtyOf(box, 'OIL-001'), '1.5');
    await user.type(within(box).getByLabelText(/Reason/), 'Leaking');
    await user.keyboard('{F5}');
    await within(box).findByText('Not enough stock');
    expect(toasts.items).toEqual([]);
    await user.keyboard('{Control>}{Enter}{/Control}');

    await waitFor(() => expect(backend.count('purchase_return_post')).toBe(2));
    const [first, second] = backend.requestsFor('purchase_return_post') as Record<
      string,
      unknown
    >[];
    expect(second).toEqual({ ...first, acknowledged_warnings: [NEGATIVE.key] });
    const drafts = backend.requestsFor('purchase_return_from_grn');
    expect(drafts[1]).toEqual(drafts[0]);
  });

  it('a cash GRN is paid back in cash unless the user chooses otherwise', async () => {
    backend.on('grn_get', () => backendGrn({ lines: LINES, payment_type: 'CASH' }));
    const { user, box } = await openReturn();
    await user.type(qtyOf(box, 'BRK-001'), '1');
    await user.type(within(box).getByLabelText(/Reason/), 'Leaking');
    await user.keyboard('{F5}');
    await waitFor(() => expect(backend.count('purchase_return_save_draft')).toBe(1));
    expect(backend.requestsFor('purchase_return_save_draft')[0]).toMatchObject({
      refund_type: 'CASH',
    });
  });

  it('F5 after a lost answer must finish the posted return, not say it cannot change', async () => {
    // The backend posted the return, but the answer never arrived.
    let posted = false;
    backend
      .on('purchase_return_post', () => {
        if (posted) return postedAnswer(); // the request id replays the first result
        posted = true;
        throw new Error('connection lost');
      })
      .on('purchase_return_save_draft', () => {
        if (posted)
          throw backendError('CONFLICT', 'This purchase return is posted and cannot change');
        return returnDoc();
      });
    const { user, box } = await openReturn();
    await user.type(qtyOf(box, 'BRK-001'), '1');
    await user.type(within(box).getByLabelText(/Reason/), 'Leaking');
    await user.keyboard('{F5}');
    await within(box).findByRole('alert');
    await user.keyboard('{F5}');
    expect(await screen.findByRole('dialog', { name: 'PR-000044' })).toBeInTheDocument();
    // Only the post went again, with the same id.
    expect(backend.count('purchase_return_save_draft')).toBe(1);
    const [first, second] = backend.requestsFor('purchase_return_post');
    expect(second).toEqual(first);
  });

  it('other quantities after a post without an answer are not sent', async () => {
    backend.on('purchase_return_post', () => {
      throw new Error('connection lost');
    });
    const { user, box } = await openReturn();
    await user.type(qtyOf(box, 'BRK-001'), '1');
    await user.type(within(box).getByLabelText(/Reason/), 'Leaking');
    await user.keyboard('{F5}');
    await within(box).findByText(/may already be posted/);
    backend.on('purchase_return_post', postedAnswer);
    await user.clear(qtyOf(box, 'BRK-001'));
    await user.type(qtyOf(box, 'BRK-001'), '2');
    await user.keyboard('{F5}');
    await within(box).findByText(/check the supplier account/);
    expect(backend.count('purchase_return_post')).toBe(1);
    expect(backend.count('purchase_return_save_draft')).toBe(1);

    await user.clear(qtyOf(box, 'BRK-001'));
    await user.type(qtyOf(box, 'BRK-001'), '1');
    await user.keyboard('{F5}');
    expect(await screen.findByRole('dialog', { name: 'PR-000044' })).toBeInTheDocument();
  });

  it('a quantity that cannot be read or was cleared is never posted', async () => {
    const { user, box } = await openReturn();
    await user.type(within(box).getByLabelText(/Reason/), 'Leaking');
    const qty = qtyOf(box, 'OIL-001');
    await user.type(qty, '1x5{F5}');
    expect(within(box).getByText('Check the number')).toBeInTheDocument();
    expect(qty).toHaveFocus();
    await user.clear(qty);
    await user.keyboard('{F5}');
    expect(within(box).getByText('Enter a value')).toBeInTheDocument();
    expect(backend.count('purchase_return_from_grn')).toBe(0);
  });

  it('with the stock policy BLOCK a supervisor approves the return, then it is posted', async () => {
    backend
      .on('purchase_return_post', (req) => {
        if (req.approval_token === 'tok-1') return postedAnswer();
        throw backendError('APPROVAL_REQUIRED', 'A supervisor approval is required', {
          reason: 'NEGATIVE_STOCK',
        });
      })
      .on('auth_approve', () => ({ approval_token: 'tok-1', approver_name: 'Super' }) as never);
    const { user, box } = await openReturn();
    await user.type(qtyOf(box, 'BRK-001'), '1');
    await user.type(within(box).getByLabelText(/Reason/), 'Leaking');
    await user.keyboard('{F5}');
    await screen.findByText(/Returning more than the stock on hand/);
    await user.keyboard('sup{Enter}4821{Enter}Agreed{Enter}');

    expect(await screen.findByRole('dialog', { name: 'PR-000044' })).toBeInTheDocument();
    expect(backend.requestsFor('auth_approve')[0]).toMatchObject({
      action: 'stock.adjust.approve',
      entity_type: 'purchase_return',
      entity_id: 44,
    });
    const [first, second] = backend.requestsFor('purchase_return_post') as Record<
      string,
      unknown
    >[];
    expect(second).toEqual({ ...first, approval_token: 'tok-1' });
  });
});

describe('print a GRN (F13-FR-011)', () => {
  it('F8 shows the GRN without printing it; F8 there prints it once', async () => {
    backend
      .on('print_preview', () => preview('GOODS RECEIVED'))
      .on('grn_print', () => ({ content: 'GOODS RECEIVED', copy_no: 1 }));
    const user = await openGrn();
    await user.keyboard('{F8}');
    expect(await screen.findByRole('dialog')).toHaveTextContent('GOODS RECEIVED');
    expect(backend.requestsFor('print_preview')).toEqual([previewed('GRN', 7)]);
    expect(backend.count('grn_print')).toBe(0);
    await user.keyboard('{F8}');
    await waitFor(() => expect(backend.count('grn_print')).toBe(1));
  });
});

describe('reverse a GRN (F13-FR-012)', () => {
  it('f13_fr_012 sends the reason with a request id and shows the GRN as reversed', async () => {
    backend.on('grn_reverse', () => backendGrn({ status: 'REVERSED', lines: LINES }));
    const user = await openGrn();
    await user.keyboard('{Alt>}v{/Alt}');
    await screen.findByRole('dialog', { name: 'Reverse GRN' });
    backend.on('grn_get', () => backendGrn({ status: 'REVERSED', lines: LINES }));
    await user.keyboard('Entered twice{F5}');

    expect(await screen.findByText('Reversed')).toBeInTheDocument();
    expect(backend.requestsFor('grn_reverse')).toEqual([
      { client_request_id: expect.stringMatching(/.+/), grn_id: 7, reason: 'Entered twice' },
    ]);
    // A reversed GRN takes no second reversal and no return.
    await user.keyboard('{Alt>}v{/Alt}{Alt>}r{/Alt}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByRole('button', { name: /Return goods/ })).toBeNull();
  });

  it('a refused reversal keeps its request id for the retry', async () => {
    backend.on('grn_reverse', () => {
      throw backendError('CONFLICT', 'A payment is allocated to this GRN; it cannot be reversed');
    });
    const user = await openGrn();
    await user.keyboard('{Alt>}v{/Alt}');
    await screen.findByRole('dialog', { name: 'Reverse GRN' });
    await user.keyboard('Entered twice{F5}');
    await screen.findByText(/A payment is allocated/);
    await user.keyboard('{F5}');
    await waitFor(() => expect(backend.count('grn_reverse')).toBe(2));
    const [first, second] = backend.requestsFor('grn_reverse');
    expect(second).toEqual(first);
  });

  it('without the permission neither the button nor the key opens it', async () => {
    signIn('stock.receive');
    const user = await openGrn();
    await user.keyboard('{Alt>}v{/Alt}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByRole('button', { name: /Reverse/ })).toBeNull();
    // The key says why nothing opens.
    expect(toasts.items.map((i) => i.text)).toEqual([en['menu.noAccess']]);
    await user.keyboard('{Alt>}r{/Alt}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(toasts.items).toHaveLength(2);
  });
});
