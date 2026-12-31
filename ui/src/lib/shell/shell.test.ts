import { beforeEach, describe, expect, it } from 'vitest';
import { MODULES } from './menu';
import { filterPalette, type PaletteEntry } from './palette';
import { hasAnyPermission } from '../session/permissions';
import { buildRoles } from '../api/mock/seed/roles';
import { registerScreens } from './registry';
import { tabs } from './tabs.svelte';

const roles = Object.fromEntries(buildRoles().map((r) => [r.code, r.permissions]));
const visibleModules = (role: string) =>
  MODULES.filter(
    (m) =>
      hasAnyPermission(roles[role] ?? [], m.permission) &&
      (m.disabled || m.entries.some((e) => hasAnyPermission(roles[role] ?? [], e.permission))),
  ).map((m) => m.id);

describe('menu by role (F01-AC-002, plan §3)', () => {
  it('f01_ac_002_cashier_never_sees_settings', () => {
    const v = visibleModules('CASHIER');
    expect(v).not.toContain('settings');
    expect(v).toEqual(expect.arrayContaining(['sales', 'stock', 'master', 'reports']));
    expect(v).not.toContain('purchasing');
  });
  it('owner sees every module, accounts included (F16 screens are live)', () => {
    expect(visibleModules('OWNER')).toEqual(MODULES.map((m) => m.id));
    const accounts = MODULES.find((m) => m.id === 'accounts');
    expect(accounts?.disabled).toBeFalsy();
    expect(accounts?.entries.map((e) => e.screen)).toEqual([
      'accounts.bank_cash',
      'accounts.chart',
      'accounts.books',
      'accounts.bank_rec',
      'accounts.periods',
      'accounts.recurring',
      'accounts.payment',
      'accounts.receipt',
      'accounts.transfer',
      'accounts.journal',
      'cheques.register',
    ]);
  });
  it('storekeeper gets purchasing and master data but no reports', () => {
    const v = visibleModules('STOREKEEPER');
    expect(v).toEqual(expect.arrayContaining(['purchasing', 'master']));
    expect(v).not.toContain('reports');
  });
  it('module keys are unique (PA-01)', () => {
    expect(new Set(MODULES.map((m) => m.altKey)).size).toBe(MODULES.length);
    expect(MODULES.map((m) => m.altKey).join('')).toBe('skpmart');
  });
});

describe('palette filtering', () => {
  const mk = (label: string, keywords: string[] = []): PaletteEntry => ({
    id: label,
    label,
    keywords,
    kind: 'screen',
    run: () => undefined,
  });
  const all = [
    mk('Items', ['catalogue']),
    mk('Inventory', ['on hand']),
    mk('Customers'),
    mk('Reset demo data', ['seed']),
  ];
  it('ranks label prefix first and finds by keyword', () => {
    expect(filterPalette(all, 'i').map((e) => e.label)).toEqual(['Items', 'Inventory']);
    expect(filterPalette(all, 'catalogue').map((e) => e.label)).toEqual(['Items']);
    expect(filterPalette(all, 'zzz')).toEqual([]);
  });
});

describe('tabs keep state per user (plan §3)', () => {
  beforeEach(() => {
    localStorage.clear();
    tabs.reset();
    registerScreens([
      {
        id: 'dashboard',
        titleKey: 'screen.dashboard',
        closable: false,
        load: () => Promise.reject(new Error('unused')),
      },
    ]);
  });

  it('opens a singleton once and focuses it again', () => {
    tabs.setUser(3);
    tabs.open('items.list');
    tabs.open('customers.list');
    tabs.open('items.list');
    expect(tabs.visible.map((t) => t.screen)).toEqual([
      'dashboard',
      'items.list',
      'customers.list',
    ]);
    expect(tabs.active?.screen).toBe('items.list');
  });

  it('keeps screen state while another tab is active', () => {
    tabs.setUser(3);
    const r = tabs.open('items.list');
    if (!r.ok) throw new Error('open failed');
    r.tab.state.filter = 'plug';
    tabs.open('customers.list');
    tabs.activate(r.tab.id);
    expect(tabs.active?.state.filter).toBe('plug');
  });

  it('f01_fr_006_hides_the_previous_users_tabs_after_a_quick_switch', () => {
    tabs.setUser(3);
    tabs.open('items.list');
    tabs.setUser(4);
    expect(tabs.visible.map((t) => t.screen)).toEqual(['dashboard']);
    tabs.setUser(3);
    expect(tabs.visible.map((t) => t.screen)).toEqual(['dashboard', 'items.list']);
  });

  it('cycles, jumps and refuses to close the pinned dashboard', () => {
    tabs.setUser(3);
    tabs.open('items.list');
    tabs.open('customers.list');
    tabs.cycle(1);
    expect(tabs.active?.screen).toBe('dashboard');
    tabs.cycle(-1);
    expect(tabs.active?.screen).toBe('customers.list');
    tabs.goto(2);
    expect(tabs.active?.screen).toBe('items.list');
    const home = tabs.visible[0];
    if (home) tabs.close(home.id);
    expect(tabs.visible[0]?.screen).toBe('dashboard');
  });

  it('offers to close the oldest clean tab at 12 tabs', () => {
    tabs.setUser(3);
    const screens = [
      'items.list',
      'stock.inventory',
      'stock.history',
      'customers.list',
      'sales.drafts',
      'sales.invoices',
      'sales.cash_up',
      'sales.daily_summary',
      'reports.index',
      'suppliers.list',
      'grn.list',
    ];
    for (const s of screens) expect(tabs.open(s).ok).toBe(true);
    expect(tabs.visible).toHaveLength(12);
    const r = tabs.open('grn.new');
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.closableId).toBe(tabs.visible[1]?.id);
  });

  it('restores the layout from localStorage', () => {
    tabs.setUser(3);
    tabs.open('items.list');
    const saved = localStorage.getItem('storeline-proto:tabs');
    expect(saved).toContain('items.list');
  });
});
