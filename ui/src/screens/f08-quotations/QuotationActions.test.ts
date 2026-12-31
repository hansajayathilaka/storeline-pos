// F08 print, duplicate and cancel of an open quotation, over the real bridge and a fake backend.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { backendError, type FakeBackend } from '../../lib/api/bridge/testing';
import type { QuotationDetail } from '../../lib/api/generated/QuotationDetail';
import * as runtime from '../../lib/api/runtime';
import type { Session } from '../../lib/api/types';
import { keys } from '../../lib/keyboard/manager.svelte';
import { session } from '../../lib/session/session.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';
import QuotationsScreen from './QuotationsScreen.svelte';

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

const quote = (over: Partial<QuotationDetail> = {}): QuotationDetail => ({
  id: 7,
  number: 'QT-000007',
  kind: 'QUOTE',
  revision: 1,
  status: 'ISSUED',
  business_date: '2026-12-10',
  valid_until: '2026-12-24',
  customer_id: null,
  customer_name: 'Kamal',
  customer_address: '',
  customer_phone: '',
  salesperson_user_id: 1,
  salesperson_name: 'Owner',
  mechanic_id: null,
  gross: 0,
  discount: 0,
  net_total: 0,
  notes: 'Call first',
  superseded_by: null,
  cancel_reason: null,
  invoice_ids: [],
  printed_count: 0,
  lines: [],
  editable: false,
  can_revise: true,
  can_cancel: true,
  row_version: 1,
  ...over,
});

async function openQuote(status: QuotationDetail['status'] = 'ISSUED') {
  let current = quote({ status });
  backend
    .on('quotation_list', () => ({
      rows: [
        {
          id: 7,
          number: 'QT-000007',
          kind: 'QUOTE',
          revision: 1,
          status: current.status,
          business_date: '2026-12-10',
          valid_until: '2026-12-24',
          customer_name: 'Kamal',
          salesperson_user_id: 1,
          net_total: 0,
        },
      ],
    }))
    .on('quotation_get', (req) =>
      req.quotation_id === 31 ? quote({ id: 31, number: null, status: 'DRAFT' }) : current,
    )
    .on('quotation_cancel', () => (current = quote({ status: 'CANCELLED' })))
    .on('quotation_duplicate', () => quote({ id: 31, number: null, status: 'DRAFT' }))
    .on('quotation_issue', () => (current = quote({ status: 'ISSUED' })))
    .on('print_preview', () => preview('QUOTATION QT-000007'));
  const user = userEvent.setup();
  render(QuotationsScreen, {
    tab: {
      id: 'q',
      screen: 'quotations.list',
      params: {},
      title: 'q',
      state: {},
      dirty: false,
      ownerUserId: 1,
    },
  });
  (await screen.findByRole('row', { name: /QT-000007/ })).focus();
  await user.keyboard('{Enter}');
  await screen.findByRole('button', { name: /Duplicate/ });
  return user;
}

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
    permissions: ['sales.*'],
  } as unknown as Session;
});

describe('an open quotation', () => {
  it('f08_fr_005 F8 shows it without printing; F8 there prints it by its id', async () => {
    const user = await openQuote();
    await user.keyboard('{F8}');
    expect(await screen.findByRole('dialog', { name: 'QT-000007' })).toHaveTextContent(
      'QUOTATION QT-000007',
    );
    expect(backend.requestsFor('print_preview')).toEqual([previewed('QUOTATION', 7)]);
    expect(backend.count('print_document')).toBe(0);
    await user.keyboard('{F8}');
    await waitFor(() => expect(backend.count('print_document')).toBe(1));
    expect(backend.requestsFor('print_document')[0]).toMatchObject({
      doc_type: 'QUOTATION',
      doc_id: 7,
    });
  });

  it('f08_fr_003 Alt+I issues a draft, which can then be cancelled', async () => {
    const user = await openQuote('DRAFT');
    expect(screen.queryByRole('button', { name: /Cancel quotation/ })).toBeNull();
    await user.keyboard('{Alt>}ii{/Alt}');
    await screen.findByRole('button', { name: /Cancel quotation/ });
    expect(backend.requestsFor('quotation_issue')).toEqual([{ quotation_id: 7 }]);
    expect(toasts.items[0]?.text).toContain('QT-000007');
    expect(screen.queryByRole('button', { name: /Issue/ })).toBeNull();
  });

  it('f08_fr_003 only a draft can be issued', async () => {
    const user = await openQuote();
    await user.keyboard('{Alt>}i{/Alt}');
    expect(screen.queryByRole('button', { name: /Issue/ })).toBeNull();
    expect(backend.count('quotation_issue')).toBe(0);
  });

  it('a copy whose answer was lost is asked for again with the same id', async () => {
    const user = await openQuote();
    let lost = true;
    backend.on('quotation_duplicate', () => {
      if (lost) {
        lost = false;
        throw new Error('connection lost');
      }
      return quote({ id: 31, number: null, status: 'DRAFT' });
    });
    await user.keyboard('{Alt>}d{/Alt}');
    await waitFor(() => expect(toasts.items).toHaveLength(1));
    await user.keyboard('{Alt>}d{/Alt}');
    await waitFor(() => expect(backend.count('quotation_duplicate')).toBe(2));
    const [first, second] = backend.requestsFor('quotation_duplicate');
    expect(second).toEqual(first);
  });

  it('f08_fr_007 Alt+D copies it and the next save goes to the copy, not to the original', async () => {
    const user = await openQuote();
    await user.keyboard('{Alt>}d{/Alt}');
    await waitFor(() => expect(toasts.items).toHaveLength(1));
    expect(backend.requestsFor('quotation_duplicate')).toEqual([
      { client_request_id: expect.stringMatching(/.+/), quotation_id: 7 },
    ]);
    expect(backend.requestsFor('quotation_get').at(-1)).toEqual({ quotation_id: 31 });

    backend.on('quotation_save', () => quote({ id: 31, status: 'DRAFT' }));
    await user.keyboard('{F5}');
    await waitFor(() => expect(backend.count('quotation_save')).toBe(1));
    expect(backend.requestsFor('quotation_save')[0]).toMatchObject({ quotation_id: 31 });
    expect(backend.count('quotation_new_draft')).toBe(0);
  });

  it('Alt+D pressed twice must make one copy', async () => {
    const user = await openQuote();
    // An answer over the network takes longer than a second key press.
    let answer: () => void = () => undefined;
    backend.on(
      'quotation_duplicate',
      () =>
        new Promise((done) => {
          answer = () => done(quote({ id: 31, number: null, status: 'DRAFT' }));
        }),
    );
    await user.keyboard('{Alt>}dd{/Alt}');
    const sent = backend.count('quotation_duplicate');
    answer();
    expect(sent).toBe(1);
  });

  it('f08_fr_003 cancels it with a reason, and then offers no second cancel', async () => {
    const user = await openQuote();
    await user.keyboard('{Alt>}x{/Alt}');
    const box = await screen.findByRole('dialog', { name: 'Cancel quotation' });
    expect(box).toHaveTextContent('QT-000007');
    await user.keyboard('Customer left{F5}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(backend.requestsFor('quotation_cancel')).toEqual([
      { quotation_id: 7, reason: 'Customer left' },
    ]);
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: /Cancel quotation/ })).toBeNull(),
    );
  });

  it('a refused cancel stays open with the message', async () => {
    const user = await openQuote();
    backend.on('quotation_cancel', () => {
      throw backendError('CONFLICT', 'A converted quotation cannot be cancelled');
    });
    await user.keyboard('{Alt>}x{/Alt}');
    await screen.findByRole('dialog', { name: 'Cancel quotation' });
    await user.keyboard('Customer left{F5}');
    expect(
      await screen.findByText('A converted quotation cannot be cancelled'),
    ).toBeInTheDocument();
  });

  it.each(['CONVERTED', 'DRAFT'] as const)('a %s quotation cannot be cancelled', async (status) => {
    const user = await openQuote(status);
    expect(screen.queryByRole('button', { name: /Cancel quotation/ })).toBeNull();
    await user.keyboard('{Alt>}x{/Alt}');
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
