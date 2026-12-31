// F02-FR-004 printer profiles, the document map and the test page, over the real bridge.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { backendError, backendPrinter, type FakeBackend } from '../../lib/api/bridge/testing';
import * as runtime from '../../lib/api/runtime';
import type { Session } from '../../lib/api/types';
import { keys } from '../../lib/keyboard/manager.svelte';
import { session } from '../../lib/session/session.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';
import PrintersScreen from './PrintersScreen.svelte';

vi.mock('../../lib/api/runtime', async () => {
  const { FakeBackend: Fake } = await import('../../lib/api/bridge/testing');
  const { BridgeTransport } = await import('../../lib/api/bridge/BridgeTransport');
  const fake = new Fake();
  return { transport: new BridgeTransport(fake), demo: null, prototypeTools: false, fake };
});

const backend = (runtime as unknown as { fake: FakeBackend }).fake;
const THERMAL = backendPrinter({
  id: 8,
  name: 'Till thermal',
  kind: 'THERMAL',
  os_printer_name: 'XP-80',
  columns: 42,
  lines_per_page: null,
  cut_paper: true,
  drawer_kick: true,
  is_default: false,
});
const OLD = backendPrinter({ id: 9, name: 'Old printer', is_active: false, is_default: false });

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
    permissions: ['settings.*'],
  } as unknown as Session;
  backend
    .on('printer_profiles_list', () => ({ profiles: [backendPrinter(), THERMAL, OLD] }))
    .on('document_printer_map_get', () => ({
      entries: [
        { doc_type: 'INVOICE', user_id: null, printer_profile_id: 7, copies: 2 },
        { doc_type: 'RECEIPT', user_id: 4, printer_profile_id: 8, copies: 1 },
      ],
    }))
    .on('document_templates_list', () => ({ templates: [] }))
    .on('sales_invoice_search', () => ({ rows: [] }) as never)
    .on('grn_search', () => ({ rows: [] }))
    .on('print_log_list', () => ({ entries: [] }))
    .on('printer_profile_save', () => backendPrinter())
    .on('document_printer_map_set', () => ({ entries: [] }));
});

async function open() {
  render(PrintersScreen, {
    tab: {
      id: 'p',
      screen: 'settings.printers',
      params: {},
      title: 'p',
      state: {},
      dirty: false,
      ownerUserId: 1,
    },
  });
  await screen.findByRole('row', { name: /Till thermal/ });
  return userEvent.setup();
}
const button = (row: RegExp, name: string) =>
  within(screen.getAllByRole('row', { name: row })[0]!).getByRole('button', { name });
const closed = () => waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

describe('printer profile (F02-FR-004)', () => {
  it('f02_fr_004 a new thermal printer sends the settings of its kind only', async () => {
    const user = await open();
    await user.keyboard('{Alt>}p{/Alt}');
    const box = await screen.findByRole('dialog', { name: 'New printer' });
    await user.keyboard('Counter');
    await user.type(within(box).getByLabelText(/Printer name in Windows/), ' XP-80 ');
    await user.click(within(box).getByRole('checkbox', { name: 'Open the cash drawer' }));
    await user.keyboard('{F5}');
    await closed();
    expect(backend.requestsFor('printer_profile_save')).toEqual([
      {
        client_request_id: expect.stringMatching(/.+/),
        name: 'Counter',
        kind: 'THERMAL',
        os_printer_name: 'XP-80',
        columns: 48,
        condensed: false,
        cut_paper: true,
        drawer_kick: true,
        is_active: true,
      },
    ]);
  });

  it('an edit without changes sends the profile as it is stored', async () => {
    const user = await open();
    await user.click(button(/Till thermal/, 'Edit'));
    await screen.findByRole('dialog', { name: 'Edit printer' });
    await user.keyboard('{F5}');
    await closed();
    expect(backend.requestsFor('printer_profile_save')[0]).toEqual({
      client_request_id: expect.stringMatching(/.+/),
      id: 8,
      name: 'Till thermal',
      kind: 'THERMAL',
      os_printer_name: 'XP-80',
      columns: 42,
      condensed: false,
      cut_paper: true,
      drawer_kick: true,
      is_active: true,
    });
  });

  it('changing the kind to A4 drops the columns the backend would refuse', async () => {
    const user = await open();
    await user.click(button(/Counter dot matrix/, 'Edit'));
    const box = await screen.findByRole('dialog', { name: 'Edit printer' });
    await user.selectOptions(within(box).getAllByRole('combobox')[0]!, 'A4');
    await user.keyboard('{F5}');
    await closed();
    const [req] = backend.requestsFor('printer_profile_save') as Record<string, unknown>[];
    expect(req).toMatchObject({ id: 7, kind: 'A4', os_printer_name: 'EPSON LX-350' });
    expect(req).not.toHaveProperty('columns');
    expect(req).not.toHaveProperty('lines_per_page');
  });
});

describe('printer for a document (F02-FR-004)', () => {
  it('a change keeps the document, sends its backend name and offers no inactive printer', async () => {
    const user = await open();
    await user.click(button(/invoice.*Counter dot matrix/i, 'Edit'));
    const box = await screen.findByRole('dialog', { name: 'Printer for a document' });
    const [doc, printer] = within(box).getAllByRole('combobox');
    expect(doc).toHaveValue('INVOICE');
    expect(printer).toHaveValue('7');
    expect(
      within(printer!)
        .getAllByRole('option')
        .map((o) => o.textContent),
    ).toEqual(['No printer', 'Counter dot matrix', 'Till thermal']);
    await user.selectOptions(printer!, '8');
    await user.keyboard('{F5}');
    await closed();
    expect(backend.requestsFor('document_printer_map_set')).toEqual([
      { doc_type: 'INVOICE', printer_profile_id: 8, copies: 2 },
    ]);
  });

  it('No printer clears the choice, and zero copies is refused', async () => {
    const user = await open();
    await user.keyboard('{Alt>}d{/Alt}');
    const box = await screen.findByRole('dialog', { name: 'Printer for a document' });
    await user.selectOptions(within(box).getAllByRole('combobox')[0]!, 'RECEIPT');
    const copies = within(box).getByRole('spinbutton');
    await user.clear(copies);
    await user.keyboard('{F5}');
    expect(await within(box).findByRole('alert')).toHaveTextContent('required');
    expect(backend.count('document_printer_map_set')).toBe(0);
    await user.type(copies, '3');
    await user.keyboard('{F5}');
    await closed();
    expect(backend.requestsFor('document_printer_map_set')).toEqual([
      { doc_type: 'RECEIPT', copies: 3 },
    ]);
  });
});

describe('test page', () => {
  it('prints on the printer of the row and says where it went', async () => {
    backend.on('printer_test', () => ({
      destination: 'Windows printer queue, 1 job(s)',
      pages: 1,
    }));
    const user = await open();
    await user.click(button(/Till thermal/, 'Test page'));
    await waitFor(() => expect(toasts.items[0]?.text).toContain('Windows printer queue'));
    expect(backend.requestsFor('printer_test')).toEqual([{ printer_profile_id: 8 }]);
  });

  it('a printer that does not answer is said in red', async () => {
    backend.on('printer_test', () => {
      throw backendError('PRINT_FAILED', 'Check the printer and try again');
    });
    const user = await open();
    await user.click(button(/Till thermal/, 'Test page'));
    await waitFor(() =>
      expect(toasts.items[0]).toMatchObject({
        text: 'Check the printer and try again',
        tone: 'danger',
      }),
    );
  });
});
