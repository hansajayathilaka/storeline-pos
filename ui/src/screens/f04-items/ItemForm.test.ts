import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import type { Component } from 'svelte';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import type { api as Client } from '../../lib/api/client';
import type { ScreenProps } from '../../lib/shell/registry';
import type { Tab } from '../../lib/shell/tabs.svelte';
import en from '../../lib/i18n/en.json';

type Api = typeof Client;

let ItemListScreen: Component<ScreenProps>;
let ItemCardScreen: Component<ScreenProps>;
let api: Api;
let detach: () => void;

function tab(name: 'list' | 'card', params: Record<string, unknown> = {}): Tab {
  return {
    id: `test-items-${name}`,
    screen: `items.${name}`,
    params,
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
  const { session } = await import('../../lib/session/session.svelte');
  await session.login('OWNER', '1111');
  const { keys } = await import('../../lib/keyboard/manager.svelte');
  detach = keys.attach(window);
  ItemListScreen = (await import('./ItemListScreen.svelte')).default;
  ItemCardScreen = (await import('./ItemCardScreen.svelte')).default;
});

afterAll(() => detach());

type User = ReturnType<typeof userEvent.setup>;

const vehicles = (scope: HTMLElement) =>
  within(scope).getByRole('combobox', { name: en['catalog.col.vehicles'] });

async function openCreate(user: User): Promise<HTMLElement> {
  render(ItemListScreen, { tab: tab('list') });
  // The pick-lists are loaded once the filter has its options.
  await screen.findByRole('option', { name: 'NGK' });
  await user.keyboard('{Insert}');
  return screen.findByRole('dialog', { name: en['catalog.newTitle'] });
}

/** Type into the multi-select and press Enter on the first match. */
async function pick(user: User, box: HTMLElement, text: string): Promise<void> {
  await user.clear(box);
  await user.type(box, `${text}{Enter}`);
}

const chips = (dialog: HTMLElement) =>
  within(dialog)
    .queryAllByRole('button', { name: /^Remove / })
    .map((b) => b.getAttribute('aria-label')?.replace('Remove ', ''));

async function openCard(id: number): Promise<void> {
  render(ItemCardScreen, { tab: tab('card', { id }) });
  await screen.findByRole('combobox', { name: en['catalog.col.vehicles'] });
  await screen.findByRole('option', { name: 'NGK' });
  // The form is filled once every list has loaded.
  await waitFor(() => expect(screen.getByLabelText(en['catalog.col.code'])).not.toHaveValue(''));
}

describe('item form vehicles (F04)', () => {
  it('f04_ac_013 vehicles are added and removed by keyboard, and two are saved', async () => {
    const user = userEvent.setup();
    const create = vi.spyOn(api.items, 'create');
    const dialog = await openCreate(user);
    await user.type(within(dialog).getByLabelText(en['catalog.col.code']), 'T-VEH-1');
    await user.type(within(dialog).getByLabelText(en['catalog.col.description']), 'Test part');
    await user.selectOptions(
      within(dialog).getByRole('combobox', { name: en['catalog.category'] }),
      'Brakes',
    );

    const box = vehicles(dialog);
    await pick(user, box, 'ct100');
    await pick(user, box, 'tvs king');
    expect(chips(dialog)).toEqual(['Bajaj CT100', 'TVS King']);

    // Backspace in the empty field removes the last one; Escape closes only the list.
    await user.clear(box);
    await user.keyboard('{Backspace}');
    expect(chips(dialog)).toEqual(['Bajaj CT100']);
    await pick(user, box, 'tvs king');
    await user.keyboard('{Escape}');
    expect(within(dialog).queryByRole('listbox')).toBeNull();

    await user.keyboard('{F5}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    const saved = await create.mock.results[0]!.value;
    expect(saved.fitments.map((f: { model: string }) => f.model)).toEqual(['CT100', 'King']);
    create.mockRestore();
  });

  it('f04_ac_009 all models of a brand replaces its single model', async () => {
    const user = userEvent.setup();
    const dialog = await openCreate(user);
    const box = vehicles(dialog);
    await pick(user, box, 'bajaj ct100');
    await pick(user, box, 'bajaj (all');
    expect(chips(dialog)).toEqual([`Bajaj (${en['catalog.allModels']})`]);
  });

  it('f03_fr_006 quick-add selects the new make and keeps what was typed', async () => {
    const user = userEvent.setup();
    const [hit] = await api.items.search({ query: 'MBRK CT100 01', limit: 1 });
    await openCard(hit!.id);
    const bin = screen.getByLabelText(en['catalog.bin']);
    await user.clear(bin);
    await user.type(bin, 'T-KEEP');

    await user.click(screen.getByRole('button', { name: en['reflist.add.MAKE'] }));
    const add = await screen.findByRole('dialog', { name: en['reflist.add.MAKE'] });
    await user.type(within(add).getByLabelText(en['reflist.name']), 'quickmake');
    await user.keyboard('{F5}');

    // F03-AC-007: the new make is chosen on the item form in the same session.
    const make = screen.getByRole('combobox', { name: en['catalog.make'] });
    await waitFor(() =>
      expect((make as HTMLSelectElement).selectedOptions[0]?.textContent?.trim()).toBe('QUICKMAKE'),
    );
    expect(bin).toHaveValue('T-KEEP');
  });

  it('f04_ac_008 saving another change sends no vehicles', async () => {
    const user = userEvent.setup();
    const [hit] = await api.items.search({ query: 'MBRK CT100 01', limit: 1 });
    const update = vi.spyOn(api.items, 'update');
    await openCard(hit!.id);
    await user.type(screen.getByLabelText(en['catalog.bin']), 'X');
    await user.keyboard('{F5}');
    await waitFor(() => expect(update).toHaveBeenCalled());
    expect(update.mock.calls[0]![0].fitments).toBeUndefined();
    update.mockRestore();
  });

  it('f03_ac_006 a deactivated brand leaves the list but stays on its items', async () => {
    const brand = (await api.refdata.entries({ kind: 'VEHICLE_BRAND' })).find(
      (b) => b.name === 'Yamaha',
    )!;
    // Universal items match every vehicle filter, so take one that names the brand.
    const hits = await api.items.search({ query: '', vehicle_brand_id: brand.id, limit: 200 });
    const hit = hits.find((h) => h.vehicles.includes('Yamaha'));
    await api.refdata.deactivate({ kind: 'VEHICLE_BRAND', id: brand.id });

    const user = userEvent.setup();
    await openCard(hit!.id);
    const marked = `(${en['catalog.inactive']})`;
    expect(chips(document.body).some((c) => c?.includes('Yamaha') && c.includes(marked))).toBe(
      true,
    );
    await user.type(vehicles(document.body), 'yamaha');
    const offered = within(screen.getByRole('listbox')).queryAllByRole('option');
    expect(offered.every((o) => o.textContent?.includes(marked))).toBe(true);
  });
});
