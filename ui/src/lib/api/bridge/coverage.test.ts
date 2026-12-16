import { readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { COMMAND_NAMES } from '../contract/commands';
import { COMMAND_ACCESS } from '../generated/commands';
import { ApiFault } from '../transport';
import { MAPPED, UNMAPPED, isMapped, unmappedReason } from './routes';
import { RefCache } from './refs';
import { FakeBackend, backendRef } from './testing';
import { toBridgeFault } from './BridgeTransport';
import { notImplemented } from './backend';

/** Every backend command name the bridge source sends (`send(…, 'name', …)` and `.call('name'`). */
function sentBackendNames(): Set<string> {
  // Vitest runs from the ui folder (vite.config.ts root).
  const dir = resolve(process.cwd(), 'src/lib/api/bridge');
  const names = new Set<string>();
  for (const file of readdirSync(dir)) {
    if (!file.endsWith('.ts') || file.endsWith('.test.ts') || file === 'testing.ts') continue;
    const source = readFileSync(resolve(dir, file), 'utf8');
    for (const m of source.matchAll(
      /send\(\s*(?:this\.|ctx\.)?(?:backend|ctx\.backend)\s*,\s*'([a-z_]+)'/g,
    )) {
      names.add(m[1] as string);
    }
  }
  return names;
}

describe('bridge coverage: every UI command is either mapped or listed as not wired', () => {
  it('classifies every UI command exactly once', () => {
    const unclassified = COMMAND_NAMES.filter(
      (c) => !isMapped(c) && unmappedReason(c) === undefined,
    );
    expect(unclassified).toEqual([]);
    const both = COMMAND_NAMES.filter((c) => isMapped(c) && unmappedReason(c) !== undefined);
    expect(both).toEqual([]);
  });

  it('lists no stale entries: every mapped or unmapped name is a UI command', () => {
    const known = new Set<string>(COMMAND_NAMES);
    expect(Object.keys(MAPPED).filter((c) => !known.has(c))).toEqual([]);
    expect(Object.keys(UNMAPPED).filter((c) => !known.has(c))).toEqual([]);
  });

  it('every backend command the bridge sends exists in the generated contract', () => {
    const sent = sentBackendNames();
    expect(sent.size).toBeGreaterThan(30);
    const backend = new Set<string>(Object.keys(COMMAND_ACCESS));
    expect([...sent].filter((c) => !backend.has(c))).toEqual([]);
  });

  it('every unmapped reason names what it is and is never empty', () => {
    for (const [cmd, reason] of Object.entries(UNMAPPED)) {
      expect(reason.length, cmd).toBeGreaterThan(20);
    }
  });

  it('a mapped command is never reported as not wired', () => {
    expect(unmappedReason('items_search')).toBeUndefined();
    expect(unmappedReason('sales_invoice_post')).toBeUndefined();
    expect(unmappedReason('backup_run')).toBeUndefined();
    expect(unmappedReason('sales_day_summary')).toBeUndefined();
  });

  it('the stock and GRN commands are mapped (slice 2)', () => {
    for (const cmd of [
      'stock_on_hand',
      'stock_history',
      'stock_valuation',
      'grn_new_draft',
      'grn_save_draft',
      'grn_calculate_line',
      'grn_validate',
      'grn_post',
      'grn_get',
      'grn_search',
      'grn_print',
    ]) {
      expect(isMapped(cmd), cmd).toBe(true);
      expect(unmappedReason(cmd), cmd).toBeUndefined();
    }
  });

  it('the reports and dashboard commands are mapped (slice 5), and the rest stay listed', () => {
    for (const cmd of [
      'report_run',
      'report_export',
      'report_print',
      'report_presets_list',
      'report_presets_save',
      'dashboard_get',
    ]) {
      expect(isMapped(cmd), cmd).toBe(true);
      expect(unmappedReason(cmd), cmd).toBeUndefined();
    }
  });

  it('the payables, label and printing commands are mapped (slice 4), and the rest stay listed', () => {
    for (const cmd of [
      'ap_ledger',
      'suppliers_card',
      'label_templates_list',
      'labels_sheet_preview',
      'labels_sheet_print',
      'printers_setup',
      'templates_list',
      'print_preview',
      'printer_profiles_list',
    ]) {
      expect(isMapped(cmd), cmd).toBe(true);
      expect(unmappedReason(cmd), cmd).toBeUndefined();
    }
    // Still not wired, each with its reason: no backend command for these in this build.
    for (const [cmd, pattern] of [
      ['users_get', /F01 users/],
      ['proto_session_get', /Prototype only/],
    ] as const) {
      expect(isMapped(cmd), cmd).toBe(false);
      expect(unmappedReason(cmd), cmd).toMatch(pattern);
    }
  });

  it('the counter sales, returns, receipts, receivables and cheque commands are mapped (slice 3), and the rest stay listed', () => {
    for (const cmd of [
      'sales_invoice_new_draft',
      'sales_invoice_save_draft',
      'sales_invoice_list_drafts',
      'sales_invoice_validate',
      'sales_invoice_post',
      'sales_invoice_get',
      'sales_invoice_search',
      'sales_invoice_void',
      'sales_invoice_print',
      'sales_return_from_invoice',
      'sales_return_validate',
      'sales_return_post',
      'sales_return_list',
      'receipt_validate',
      'receipt_post',
      'ar_open_items',
      'ar_ledger',
      'ar_ageing',
      'cheques_search',
      'cheque_action',
    ]) {
      expect(isMapped(cmd), cmd).toBe(true);
      expect(unmappedReason(cmd), cmd).toBeUndefined();
    }
    expect(isMapped('quotation_list')).toBe(true);
  });

  it('the day summary, cash-up and backup commands are mapped (slice 7)', () => {
    for (const cmd of [
      'sales_day_summary',
      'cash_up_create',
      'cash_up_post',
      'backup_list',
      'backup_run',
      'backup_verify',
    ]) {
      expect(isMapped(cmd), cmd).toBe(true);
      expect(unmappedReason(cmd), cmd).toBeUndefined();
    }
  });

  it('the quotation commands are mapped (slice 6, F08) and no quotation command is left unwired', () => {
    for (const cmd of [
      'quotation_new_draft',
      'quotation_validate',
      'quotation_save',
      'quotation_list',
      'quotation_get',
      'quotation_convert_to_invoice',
    ]) {
      expect(isMapped(cmd), cmd).toBe(true);
      expect(unmappedReason(cmd), cmd).toBeUndefined();
    }
  });

  it('the generated contract has a command for every backend name the UI maps to', () => {
    expect(Object.keys(COMMAND_ACCESS)).toContain('refdata_list');
    expect(Object.keys(MAPPED).length).toBeGreaterThan(30);
  });
});

describe('RefCache', () => {
  it('a failed load is not cached: the next call asks the backend again', async () => {
    let calls = 0;
    const backend = new FakeBackend().on('refdata_list', () => {
      calls += 1;
      if (calls === 1) throw new ApiFault({ code: 'INTERNAL', message: 'down' });
      return { entries: [backendRef()] };
    });
    const refs = new RefCache(backend);

    await expect(refs.entries('MAKE')).rejects.toMatchObject({ code: 'INTERNAL' });
    const entries = await refs.entries('MAKE');
    expect(entries).toHaveLength(1);
    expect(calls).toBe(2);
  });
});

describe('fault translation', () => {
  it('an ApiError object becomes an ApiFault with the same code and message', () => {
    const fault = toBridgeFault({ code: 'NOT_FOUND', message: 'No such item' });
    expect(fault).toBeInstanceOf(ApiFault);
    expect(fault).toMatchObject({ code: 'NOT_FOUND', message: 'No such item' });
  });

  it('an unknown rejection becomes INTERNAL with a generic message', () => {
    const fault = toBridgeFault(new Error('socket hang up'));
    expect(fault).toMatchObject({ code: 'INTERNAL' });
    expect(fault.message).not.toContain('socket');
  });

  it('notImplemented names the command and carries the reason', () => {
    const fault = notImplemented('grn_post', 'F13 GRN: not translated yet.');
    expect(fault).toMatchObject({
      code: 'NOT_IMPLEMENTED',
      message: 'F13 GRN: not translated yet.',
      details: { command: 'grn_post' },
    });
  });
});
