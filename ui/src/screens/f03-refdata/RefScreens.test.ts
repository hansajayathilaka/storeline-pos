import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import type { Component } from 'svelte';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { api as Client } from '../../lib/api/client';
import type { session as SessionStore } from '../../lib/session/session.svelte';
import type { ScreenProps } from '../../lib/shell/registry';
import type { Tab } from '../../lib/shell/tabs.svelte';

type Api = typeof Client;
type Session = typeof SessionStore;

let RefListScreen: Component<ScreenProps>;
let VehiclesScreen: Component<ScreenProps>;
let Confirm: Component;
let api: Api;
let session: Session;
let detach: () => void;

type Screen = 'makes' | 'categories' | 'vehicles' | 'lists';

function tab(name: Screen): Tab {
  return {
    id: `test-${name}`,
    screen: `refdata.${name}`,
    params: {},
    title: name,
    state: {},
    dirty: false,
    ownerUserId: 1,
  };
}

beforeAll(async () => {
  localStorage.setItem(
    'storeline-proto:demo',
    JSON.stringify({ latency: 'zero', printerOffline: false }),
  );
  ({ api } = await import('../../lib/api/client'));
  ({ session } = await import('../../lib/session/session.svelte'));
  await session.login('OWNER', '1111');
  const { keys } = await import('../../lib/keyboard/manager.svelte');
  detach = keys.attach(window);
  RefListScreen = (await import('./RefListScreen.svelte')).default;
  VehiclesScreen = (await import('./VehiclesScreen.svelte')).default;
  Confirm = (await import('../../lib/components/Confirm.svelte')).default;
});

afterAll(() => detach());

type User = ReturnType<typeof userEvent.setup>;

async function open(name: Screen) {
  const user = userEvent.setup();
  render(Confirm);
  render(name === 'vehicles' ? VehiclesScreen : RefListScreen, { tab: tab(name) });
  await waitFor(() => expect(document.activeElement?.tagName).toBe('TR'));
  return user;
}

const row = (name: string) => screen.getByRole('row', { name: new RegExp(name) });
const noDialog = () => waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

/** Ins, type the name, F5. */
async function add(user: User, dialog: string, name: string): Promise<void> {
  await user.keyboard('{Insert}');
  const box = await screen.findByRole('dialog', { name: dialog });
  await user.type(within(box).getByLabelText('Name'), name);
  await user.keyboard('{F5}');
}

/** Answer Y to the Y/N question, after checking what it says. */
async function confirm(user: User, title: string): Promise<void> {
  const box = await screen.findByRole('dialog', { name: title });
  expect(box.textContent).toMatch(/Not used|: \d+/);
  await user.keyboard('y');
  await noDialog();
}

describe('reference list screens (F03)', () => {
  it('f03_ac_010 add, edit, deactivate, reactivate, merge and delete by keyboard', async () => {
    const user = await open('makes');

    await add(user, 'New make', 'zeta one');
    await noDialog();
    await add(user, 'New make', 'zeta two');
    await noDialog();
    await screen.findByRole('row', { name: /ZETA TWO/ });

    row('ZETA ONE').focus();
    await user.keyboard('{Enter}');
    const edit = await screen.findByRole('dialog', { name: 'Edit make' });
    const name = within(edit).getByLabelText('Name');
    await user.clear(name);
    await user.type(name, 'zeta first');
    await user.keyboard('{F5}');
    await noDialog();

    (await screen.findByRole('row', { name: /ZETA FIRST/ })).focus();
    await user.keyboard('{F7}');
    await confirm(user, 'Deactivate ZETA FIRST?');
    await waitFor(() => expect(screen.queryByRole('row', { name: /ZETA FIRST/ })).toBeNull());

    await user.click(screen.getByLabelText('Show inactive'));
    row('ZETA FIRST').focus();
    await user.keyboard('{F7}');
    await waitFor(() => expect(row('ZETA FIRST')).not.toHaveTextContent('Inactive'));

    row('ZETA FIRST').focus();
    await user.keyboard('{Control>}m{/Control}');
    const merge = await screen.findByRole('dialog', { name: 'Merge ZETA FIRST' });
    await user.selectOptions(within(merge).getByLabelText('Merge into'), 'ZETA TWO');
    await user.keyboard('{F5}');
    await confirm(user, 'Merge ZETA FIRST into ZETA TWO?');
    await waitFor(() => expect(row('ZETA FIRST')).toHaveTextContent('Inactive'));

    row('ZETA TWO').focus();
    await user.keyboard('{Control>}{Delete}{/Control}');
    await confirm(user, 'Delete ZETA TWO?');
    await waitFor(() => expect(screen.queryByRole('row', { name: /ZETA TWO/ })).toBeNull());
  });

  it('f03_ac_004 adding the name of a deactivated make offers to reactivate it', async () => {
    const user = await open('makes');
    const ngk = (await api.refdata.entries({ kind: 'MAKE' })).find((m) => m.name === 'NGK')!;
    const items = await api.items.search({ query: '', make_id: ngk.id, limit: 200 });
    expect(items.length).toBeGreaterThan(0);

    row('NGK').focus();
    await user.keyboard('{F7}');
    await confirm(user, 'Deactivate NGK?');
    expect((await api.refdata.list()).makes.map((m) => m.name)).not.toContain('NGK');

    await add(user, 'New make', 'ngk');
    const offer = await screen.findByRole('button', { name: 'Reactivate NGK' });
    offer.focus();
    await user.keyboard('{Enter}');
    await noDialog();

    expect((await api.refdata.list()).makes.map((m) => m.name)).toContain('NGK');
    const after = await api.items.search({ query: '', make_id: ngk.id, limit: 200 });
    expect(after.map((i) => i.id)).toEqual(items.map((i) => i.id));
  });

  it('f03_ac_002 deleting a make in use is refused', async () => {
    const user = await open('makes');
    const { toasts } = await import('../../lib/shell/toasts.svelte');
    row('NGK').focus();
    await user.keyboard('{Control>}{Delete}{/Control}');
    await confirm(user, 'Delete NGK?');
    await waitFor(() =>
      expect(toasts.items.map((i) => i.text).join(' ')).toMatch(/in use and cannot be deleted/),
    );
    expect(row('NGK')).toBeInTheDocument();
  });

  it('f03_ac_008 a repeated category short code names the category that holds it', async () => {
    const user = await open('categories');
    await user.keyboard('{Insert}');
    const box = await screen.findByRole('dialog', { name: 'New category' });
    await user.type(within(box).getByLabelText('Name'), 'brake extras');
    await user.type(within(box).getByLabelText('Short code'), 'brk');
    await user.keyboard('{F5}');
    await waitFor(() => expect(within(box).getByRole('alert')).toHaveTextContent(/Brakes/i));
    await user.keyboard('{Escape}');
    await noDialog();
  });

  it('f03_ac_010 vehicles: arrows change pane, models stay within their brand', async () => {
    const user = await open('vehicles');

    // One popup: the brand is not in the list, so it is added with its first model.
    await user.keyboard('{Insert}');
    const first = await screen.findByRole('dialog', { name: 'New vehicle model' });
    await user.type(within(first).getByLabelText('Brand'), 'Zongshen');
    await user.type(within(first).getByLabelText('Name'), 'zs 100');
    await user.keyboard('{F5}');
    await noDialog();
    (await screen.findByRole('row', { name: /^Zongshen$/ })).focus();

    await user.keyboard('{ArrowRight}');
    await add(user, 'New vehicle model', 'zs 125');
    await noDialog();
    await add(user, 'New vehicle model', 'zs 150');
    await noDialog();

    (await screen.findByRole('row', { name: /ZS 125/ })).focus();
    await user.keyboard('{Control>}m{/Control}');
    const merge = await screen.findByRole('dialog', { name: 'Merge ZS 125' });
    const options = within(merge)
      .getAllByRole('option')
      .map((o) => o.textContent);
    expect(options).toEqual(['—', 'ZS 100', 'ZS 150']);
    await user.keyboard('{Escape}');
    await noDialog();

    row('ZS 125').focus();
    await user.keyboard('{ArrowLeft}');
    await waitFor(() => expect(document.activeElement).toHaveTextContent('Zongshen'));
  });

  it('f03_ac_009 a cashier has no maintenance entry and cannot write', async () => {
    const { findEntry } = await import('../../lib/shell/menu');
    const screens = ['refdata.makes', 'refdata.categories', 'refdata.vehicles'];
    const allowed = () => screens.filter((s) => session.can(findEntry(s)!.permission));

    expect(allowed()).toEqual(screens);
    await session.login('CASH', '3333');
    expect(allowed()).toEqual([]);
    await expect(
      api.refdata.create({ client_request_id: 'x-1', kind: 'MAKE', fields: { name: 'X' } }),
    ).rejects.toMatchObject({ code: 'FORBIDDEN' });
  });
});

describe('countries, units and banks (F03 §6)', () => {
  // An earlier test signs in as the cashier.
  beforeAll(async () => {
    await session.login('OWNER', '1111');
  });

  it('f03_fr_001 one screen edits all three lists through its selector', async () => {
    const user = await open('lists');
    await add(user, 'New country', 'Narnia');
    await noDialog();
    await waitFor(() => expect(row('Narnia')).toBeTruthy());

    await user.selectOptions(screen.getByLabelText('List'), 'UNIT');
    await waitFor(() => expect(row('Litre')).toBeTruthy());
    row('Litre').focus();
    await user.keyboard('{Insert}');
    const box = await screen.findByRole('dialog', { name: 'New unit' });
    await user.type(within(box).getByLabelText('Code'), 'BOX');
    await user.type(within(box).getByLabelText('Name'), 'Box');
    await user.keyboard('{F5}');
    await noDialog();
    await waitFor(() => expect(row('BOX')).toBeTruthy());

    // A unit is addressed by its code: deactivate the new one.
    row('BOX').focus();
    await user.keyboard('{F7}');
    await confirm(user, 'Deactivate Box?');
    await waitFor(() => expect(screen.queryByRole('row', { name: /BOX/ })).toBeNull());

    await user.selectOptions(screen.getByLabelText('List'), 'BANK');
    await waitFor(() => expect(row('Seylan Bank')).toBeTruthy());
  });
});
