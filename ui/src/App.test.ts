import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import type { Component } from 'svelte';
import { beforeAll, describe, expect, it } from 'vitest';

/** Plan §10 slice 1 flow: login → Ctrl+K "items" → tab opens → Ctrl+L → PIN as another user → and back. */
describe('shell flow (keyboard only)', () => {
  let App: Component;

  beforeAll(async () => {
    // Before the mock transport is created: no artificial latency in tests.
    localStorage.setItem(
      'storeline-proto:demo',
      JSON.stringify({ latency: 'zero', printerOffline: false }),
    );
    await import('./screens');
    App = (await import('./App.svelte')).default;
  });

  const key = (init: KeyboardEventInit & { key: string }) =>
    fireEvent.keyDown(document.body, { bubbles: true, ...init });
  const ctrl = (letter: string) =>
    key({ key: letter, code: `Key${letter.toUpperCase()}`, ctrlKey: true });

  it('f01_fr_002_f01_fr_006_login_palette_tab_lock_and_quick_switch', async () => {
    const user = userEvent.setup();
    render(App);

    // S01 Login: code → Enter → PIN → Enter
    const code = await screen.findByLabelText('User code');
    await user.type(code, 'CASH{Enter}');
    await user.type(screen.getByLabelText('PIN or password'), '3333{Enter}');

    // S04 Dashboard for the Cashier, in the shell
    expect(await screen.findByRole('heading', { name: 'Hello, Kasun' })).toBeInTheDocument();
    expect(screen.getByText('PROTOTYPE · demo data')).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: /Dashboard/ })).toHaveAttribute('aria-selected', 'true');

    // F01-AC-002: no Settings module for a cashier, and nothing for "settings" in Ctrl+K
    expect(screen.queryByRole('button', { name: /^Settings/ })).toBeNull();
    expect(screen.getByRole('button', { name: /^Sales/ })).toBeInTheDocument();

    // Ctrl+K "items" → Enter → a tab opens
    await ctrl('k');
    const palette = await screen.findByRole('dialog', { name: 'Command palette' });
    const box = within(palette).getByRole('combobox');
    await user.type(box, 'settings');
    expect(within(palette).getByText('Nothing matches. Try another word.')).toBeInTheDocument();
    await user.clear(box);
    await user.type(box, 'items');
    expect(within(palette).getAllByRole('option')[0]).toHaveTextContent('Items');
    await user.keyboard('{Enter}');
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: 'Command palette' })).toBeNull(),
    );
    const itemsTab = await screen.findByRole('tab', { name: /Items/ });
    expect(itemsTab).toHaveAttribute('aria-selected', 'true');
    expect(
      await screen.findByText(
        'Catalogue of parts and products. Cost and margin need the cost permission.',
      ),
    ).toBeInTheDocument();

    // Alt+1 jumps back to the dashboard; the Items tab stays open
    await key({ key: '1', code: 'Digit1', altKey: true });
    await screen.findByRole('heading', { name: 'Hello, Kasun' });
    expect(screen.getByRole('tab', { name: /Items/ })).toHaveAttribute('aria-selected', 'false');

    // Ctrl+L locks; the Storekeeper signs in with a PIN
    await ctrl('l');
    const lock = await screen.findByRole('dialog', { name: 'Screen locked' });
    const lockCode = within(lock).getByLabelText('User code');
    await user.clear(lockCode);
    await user.type(lockCode, 'STORE{Enter}');
    await user.type(within(lock).getByLabelText('PIN or password'), '4444{Enter}');

    expect(await screen.findByRole('heading', { name: 'Hello, Ranjith' })).toBeInTheDocument();
    expect(screen.queryByRole('dialog', { name: 'Screen locked' })).toBeNull();
    // The Cashier's tab is hidden from the Storekeeper
    expect(screen.queryByRole('tab', { name: /Items/ })).toBeNull();
    // Storekeeper gets Purchasing; the cashier did not
    expect(screen.getByRole('button', { name: /^Purch/ })).toBeInTheDocument();

    // Lock again and switch back: the Cashier's tab is back
    await ctrl('l');
    const lock2 = await screen.findByRole('dialog', { name: 'Screen locked' });
    const code2 = within(lock2).getByLabelText('User code');
    await user.clear(code2);
    await user.type(code2, 'CASH{Enter}');
    await user.type(within(lock2).getByLabelText('PIN or password'), '3333{Enter}');
    expect(await screen.findByRole('heading', { name: 'Hello, Kasun' })).toBeInTheDocument();
    expect(await screen.findByRole('tab', { name: /Items/ })).toBeInTheDocument();
  });

  it('f01_ac_003_a_wrong_pin_shows_a_plain_message_and_keeps_the_screen_locked', async () => {
    const user = userEvent.setup();
    render(App); // the session store still holds the signed-in Cashier
    await screen.findByRole('heading', { name: 'Hello, Kasun' });
    await ctrl('l');
    const lock = await screen.findByRole('dialog', { name: 'Screen locked' });
    await user.type(within(lock).getByLabelText('PIN or password'), '0000{Enter}');
    expect(await within(lock).findByRole('alert')).toHaveTextContent(
      'User code or password is wrong',
    );
    expect(screen.getByRole('dialog', { name: 'Screen locked' })).toBeInTheDocument();
    // F9 must not open the calculator behind the lock
    await key({ key: 'F9' });
    expect(screen.queryByRole('dialog', { name: 'Calculator' })).toBeNull();
  });
});
