import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import type { Component } from 'svelte';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ScreenProps } from '../../lib/shell/registry';
import type { Tab } from '../../lib/shell/tabs.svelte';
import { toasts } from '../../lib/shell/toasts.svelte';

let InvoiceScreen: Component<ScreenProps>;
let detach: () => void;

function tab(): Tab {
  return {
    id: 'test-invoice',
    screen: 'sales.invoice.new',
    params: {},
    title: 'Invoice',
    state: {},
    dirty: false,
    ownerUserId: 3,
  };
}

beforeAll(async () => {
  localStorage.setItem(
    'storeline-proto:demo',
    JSON.stringify({ latency: 'zero', printerOffline: false }),
  );
  const { api } = await import('../../lib/api/client');
  const session = await api.auth.login({ user_code: 'CASH', secret: '3333' });
  api.setToken(session.token);
  const { keys } = await import('../../lib/keyboard/manager.svelte');
  detach = keys.attach(window);
  InvoiceScreen = (await import('./InvoiceScreen.svelte')).default;
});

afterAll(() => detach());

describe('invoice screen (S05, plan §11 A1)', () => {
  it('adds a line by exact item code and opens payment with F5', async () => {
    const user = userEvent.setup();
    render(InvoiceScreen, { tab: tab() });

    const lookup = await screen.findByRole('combobox', { name: 'Item' });
    expect(await screen.findByText('Net total')).toBeInTheDocument();

    await user.type(lookup, 'MBRK CT100 01');
    await user.keyboard('{Enter}');

    expect(await screen.findByText('MBRK CT100 01', { selector: 'td' })).toBeInTheDocument();
    const qty = screen.getByLabelText('Quantity for MBRK CT100 01');
    await waitFor(() => expect(document.activeElement).toBe(qty));

    await fireEvent.keyDown(document.body, { key: 'F5', bubbles: true });
    const payment = await screen.findByRole('dialog', { name: 'Payment' });
    expect(payment).toBeInTheDocument();
    expect(screen.getByText('Amount due')).toBeInTheDocument();
    const cash = screen.getByLabelText(/Amount for Cash/) as HTMLInputElement;
    await waitFor(() => expect(cash.value).not.toBe('0.00'));
    expect(cash.value).toMatch(/^\d/);
  });

  it('posts from the payment dialog and opens the print preview', async () => {
    const user = userEvent.setup();
    const t = tab();
    t.id = 'test-post';
    render(InvoiceScreen, { tab: t });
    const lookup = await screen.findByRole('combobox', { name: 'Item' });
    await user.type(lookup, 'MBRK CT100 01');
    await user.keyboard('{Enter}');
    await screen.findByLabelText('Quantity for MBRK CT100 01');

    await fireEvent.keyDown(document.body, { key: 'F5', bubbles: true });
    await screen.findByRole('dialog', { name: 'Payment' });
    await fireEvent.keyDown(document.body, { key: 'F5', bubbles: true });

    const preview = await screen.findByRole('dialog', { name: 'Print preview' });
    expect(preview).toHaveTextContent(/INV-\d{6}/);
    expect(preview).toHaveTextContent('DEMO');
  });

  it('saves a parked draft with F6', async () => {
    const user = userEvent.setup();
    const t = tab();
    t.id = 'test-park';
    render(InvoiceScreen, { tab: t });
    const lookup = await screen.findByRole('combobox', { name: 'Item' });
    await user.type(lookup, 'MBRK CT100 01');
    await user.keyboard('{Enter}');
    await screen.findByLabelText('Quantity for MBRK CT100 01');
    await fireEvent.keyDown(document.body, { key: 'F6', bubbles: true });
    await waitFor(() => expect(toasts.items.at(-1)?.text).toBe('Draft parked'));
  });

  it('opening the draft again from the drafts list returns to the tab that has it', async () => {
    const { tabs } = await import('../../lib/shell/tabs.svelte');
    tabs.setUser(3);
    const opened = tabs.open('sales.invoice.new');
    if (!opened.ok) throw new Error('no tab');
    const own = tabs.all.find((x) => x.id === opened.tab.id)!;
    render(InvoiceScreen, { tab: own });
    await waitFor(() => expect(own.params.id).toBeTruthy());

    const again = tabs.open('sales.invoice.new', { id: own.params.id, draft: {} });
    expect(again.ok && again.tab.id).toBe(own.id);
    const fresh = tabs.open('sales.invoice.new');
    expect(fresh.ok && fresh.tab.id).not.toBe(own.id);
    tabs.reset();
  });
});
