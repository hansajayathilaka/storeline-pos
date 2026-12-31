// A shop can switch vehicles, mechanics and insurance off: the menu and the palette then leave them out.
import { render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { beforeAll, beforeEach, describe, expect, it } from 'vitest';
import en from '../i18n/en.json';
import { REPORTS, reportModule } from '../reports/catalogue';
import { session } from '../session/session.svelte';
import { buildPaletteEntries } from './actions';
import type { ShopModule } from './menu';
import { moduleOn } from './modules';
import ModuleMenu from './ModuleMenu.svelte';
import { ui } from './ui.svelte';

const CASES: { module: ShopModule; menu: string; screen: string; label: string }[] = [
  {
    module: 'vehicles',
    menu: 'master',
    screen: 'refdata.vehicles',
    label: en['menu.stock.vehicles'],
  },
  {
    module: 'mechanics',
    menu: 'master',
    screen: 'mechanics.list',
    label: en['menu.mechanics.list'],
  },
  {
    module: 'insurance',
    menu: 'sales',
    screen: 'sales.insurance',
    label: en['menu.sales.insurance'],
  },
];

const set = (module: ShopModule, value: boolean): void =>
  session.applySettings([{ key: `modules.${module}`, value }]);

beforeAll(async () => {
  localStorage.setItem(
    'storeline-proto:demo',
    JSON.stringify({ latency: 'zero', printerOffline: false }),
  );
  await session.login('OWNER', '1111');
});

beforeEach(() => {
  for (const c of CASES) set(c.module, true);
  ui.openModule = null;
});

describe('shop modules (settings modules.*)', () => {
  it('counts a module as on when the backend does not send the setting', () => {
    const current = session.current!;
    session.current = { ...current, settings: {} };
    expect(CASES.every((c) => moduleOn(c.module))).toBe(true);
    session.current = current;
  });

  it.each(CASES)('$module: the menu entry goes away at once when switched off', async (c) => {
    render(ModuleMenu);
    ui.openModule = c.menu;
    expect(await screen.findByRole('menuitem', { name: new RegExp(c.label) })).toBeVisible();
    set(c.module, false);
    await tick();
    expect(screen.queryByRole('menuitem', { name: new RegExp(c.label) })).toBeNull();
    // The rest of the menu stays.
    expect(screen.getAllByRole('menuitem').length).toBeGreaterThan(1);
  });

  it.each(CASES)('$module: the palette leaves the screen out when switched off', (c) => {
    const ids = () => buildPaletteEntries().map((e) => e.id);
    expect(ids()).toContain(`screen:${c.screen}`);
    set(c.module, false);
    expect(ids()).not.toContain(`screen:${c.screen}`);
    expect(ids()).toContain('screen:items.list');
  });

  it('ties the mechanics reports and the insurance report to their module', () => {
    const of = (id: string) => reportModule(REPORTS.find((r) => r.id === id)!);
    expect(of('commission_statement')).toBe('mechanics');
    expect(of('sales_by_mechanic')).toBe('mechanics');
    expect(of('insurance_bills')).toBe('insurance');
    expect(of('sales_by_item')).toBeUndefined();
  });
});
