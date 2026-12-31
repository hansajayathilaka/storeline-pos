// Fields, columns, filters and keys of a switched-off module are hidden (settings modules.*), and the
// item card's Generate barcode button (F04-FR-004). Runs on the MockTransport.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import type { Component } from 'svelte';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api/client';
import { ApiFault } from '../lib/api/transport';
import en from '../lib/i18n/en.json';
import { keys } from '../lib/keyboard/manager.svelte';
import { session } from '../lib/session/session.svelte';
import type { ScreenProps } from '../lib/shell/registry';
import type { Tab } from '../lib/shell/tabs.svelte';
import { toasts } from '../lib/shell/toasts.svelte';
import CustomerListScreen from './f10-customers/CustomerListScreen.svelte';
import InvoiceScreen from './f06-sales/InvoiceScreen.svelte';
import ItemCardScreen from './f04-items/ItemCardScreen.svelte';
import ItemListScreen from './f04-items/ItemListScreen.svelte';
import ReportsIndexScreen from './f18-reports/ReportsIndexScreen.svelte';
import ReportViewerScreen from './f18-reports/ReportViewerScreen.svelte';
import SettingsCatalogueScreen from './f02-settings/SettingsCatalogueScreen.svelte';

let detach: () => void;
let seq = 0;

function show(
  view: Component<ScreenProps>,
  name: string,
  params: Record<string, unknown> = {},
  state: Record<string, unknown> = {},
): void {
  const tab: Tab = {
    id: `test-modules-${++seq}`,
    screen: name,
    params,
    title: name,
    state,
    dirty: false,
    ownerUserId: 1,
  };
  render(view, { tab });
}

const setAll = (value: boolean): void =>
  session.applySettings(
    ['vehicles', 'mechanics', 'insurance'].map((m) => ({ key: `modules.${m}`, value })),
  );
const legend = () => keys.help().map((l) => l.label);

beforeAll(async () => {
  localStorage.setItem(
    'storeline-proto:demo',
    JSON.stringify({ latency: 'zero', printerOffline: false }),
  );
  const { demoControls } = await import('../lib/api/client');
  demoControls?.setState({ latency: 'zero' });
  await session.login('OWNER', '1111');
  detach = keys.attach(window);
});
afterAll(() => detach());
beforeEach(() => setAll(true));

describe('switched-off modules hide their fields', () => {
  it('invoice: mechanic, vehicle and their keys follow the settings', async () => {
    show(InvoiceScreen, 'sales.invoice.new');
    expect(await screen.findByLabelText(en['invoice.vehicle'])).toBeInTheDocument();
    expect(screen.getByText('Alt+M')).toBeInTheDocument();
    expect(legend()).toContain('legend.vehicle');

    setAll(false);
    await waitFor(() => expect(screen.queryByLabelText(en['invoice.vehicle'])).toBeNull());
    expect(screen.queryByText('Alt+M')).toBeNull();
    expect(legend()).not.toContain('legend.vehicle');
    expect(legend()).not.toContain('legend.mechanic');

    await userEvent.setup().keyboard('{Alt>}m{/Alt}');
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('item list: the filter, the column and the new-item field go, and a saved filter is ignored', async () => {
    setAll(false);
    const search = vi.spyOn(api.items, 'search');
    show(
      ItemListScreen,
      'items.list',
      {},
      { vehicle: 'b:1', columns: { vehicles: true }, query: '' },
    );
    await waitFor(() => expect(search).toHaveBeenCalled());
    expect(search.mock.calls[0]![0].vehicle_brand_id).toBeUndefined();
    search.mockRestore();
    expect(screen.queryByText(en['catalog.vehicle'])).toBeNull();
    expect(screen.queryByText(en['catalog.col.vehicles'])).toBeNull();
    await userEvent.setup().keyboard('{Insert}');
    const dialog = await screen.findByRole('dialog', { name: en['catalog.newTitle'] });
    expect(within(dialog).queryByText(en['catalog.col.vehicles'])).toBeNull();
  });

  it('item card: no vehicle picker and no quick-add of a model', async () => {
    setAll(false);
    show(ItemCardScreen, 'items.card', { id: 1 });
    expect(await screen.findByLabelText(en['catalog.col.code'])).toBeInTheDocument();
    expect(screen.queryByText(en['catalog.col.vehicles'])).toBeNull();
    expect(screen.queryByRole('button', { name: en['reflist.add.VEHICLE_MODEL'] })).toBeNull();
    expect(screen.getByRole('button', { name: en['reflist.add.MAKE'] })).toBeInTheDocument();
  });

  it('customers: the Mechanic group is offered only while the module is on', async () => {
    show(CustomerListScreen, 'customers.list');
    const box = screen.getByRole('combobox', { name: en['cust.group'] });
    expect(within(box).getByRole('option', { name: en['group.MECHANIC'] })).toBeInTheDocument();
    setAll(false);
    await waitFor(() =>
      expect(within(box).queryByRole('option', { name: en['group.MECHANIC'] })).toBeNull(),
    );
  });

  it('reports: the mechanics group, the insurance report and the vehicle filter go', async () => {
    setAll(false);
    show(ReportsIndexScreen, 'reports.index');
    expect(screen.queryByRole('region', { name: en['rep.group.mechanics'] })).toBeNull();
    expect(screen.queryByText(en['rep.name.insurance_bills'])).toBeNull();
    expect(screen.getByRole('region', { name: en['rep.group.sales'] })).toBeInTheDocument();
  });

  it('report viewer: a saved vehicle filter neither shows nor narrows the report', async () => {
    setAll(false);
    const run = vi.spyOn(api.reports, 'run');
    show(
      ReportViewerScreen,
      'reports.view',
      { id: 'sales_by_item' },
      { filters: { vehicle_model_id: 3 } },
    );
    await waitFor(() => expect(run).toHaveBeenCalled());
    expect(run.mock.calls[0]![0].filters.vehicle_model_id).toBeUndefined();
    expect(screen.queryByText(en['report.filter.vehicleModel'])).toBeNull();
    run.mockRestore();
  });

  it('settings: saving the switch takes effect without a new sign-in', async () => {
    const user = userEvent.setup();
    show(SettingsCatalogueScreen, 'settings.catalogue');
    await user.click(await screen.findByRole('tab', { name: en['cfg.module.modules'] }));
    await user.click(screen.getByRole('checkbox', { name: 'modules.vehicles' }));
    await user.keyboard('{F5}');
    await waitFor(() => expect(session.setting('modules.vehicles', true)).toBe(false));
    await api.admin.updateSettings({ values: [{ key: 'modules.vehicles', value: true }] });
  });
});

describe('item card: generate barcode (F04-FR-004)', () => {
  async function openBarcodes(): Promise<ReturnType<typeof userEvent.setup>> {
    const user = userEvent.setup();
    show(ItemCardScreen, 'items.card', { id: 1 });
    await screen.findByRole('option', { name: 'NGK' });
    await waitFor(() => expect(screen.getByLabelText(en['catalog.col.code'])).not.toHaveValue(''));
    return user;
  }

  it('f04_fr_004 Alt+G adds the barcode on its tab and keeps unsaved changes', async () => {
    const direct = vi.spyOn(api, 'direct');
    const user = await openBarcodes();
    const bin = screen.getByLabelText(en['catalog.bin']);
    await user.clear(bin);
    await user.type(bin, 'KEEP-1');
    await user.keyboard('{Alt>}g{/Alt}');
    expect(direct).not.toHaveBeenCalled();

    await user.click(screen.getByRole('tab', { name: en['catalog.tab.barcodes'] }));
    await user.keyboard('{Alt>}g{/Alt}');
    expect(await screen.findByText(/^2\d{12}$/)).toBeInTheDocument();
    expect(direct).toHaveBeenCalledWith('items_generate_barcode', { id: 1 });

    await user.click(screen.getByRole('tab', { name: en['catalog.tab.general'] }));
    expect(screen.getByLabelText(en['catalog.bin'])).toHaveValue('KEEP-1');
    direct.mockRestore();
  });

  it('f04_fr_004 a refusal shows the backend message', async () => {
    const direct = vi
      .spyOn(api, 'direct')
      .mockRejectedValue(
        new ApiFault({ code: 'CONFLICT', message: 'This barcode already belongs to another item' }),
      );
    const user = await openBarcodes();
    await user.click(screen.getByRole('tab', { name: en['catalog.tab.barcodes'] }));
    await user.click(screen.getByRole('button', { name: /Generate barcode/ }));
    await waitFor(() => expect(toasts.items.at(-1)?.text).toContain('already belongs'));
    expect(screen.getByText('This barcode already belongs to another item')).toBeInTheDocument();
    direct.mockRestore();
  });
});
