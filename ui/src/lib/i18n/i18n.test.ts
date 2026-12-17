import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import en from './en.json';
import { t } from './index';

const SRC = join(__dirname, '..', '..');
const messages = en as Record<string, string>;

function walk(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    if (statSync(p).isDirectory()) return n === 'generated' ? [] : walk(p);
    return /\.(ts|svelte)$/.test(n) && !/\.test\.ts$/.test(n) ? [p] : [];
  });
}

/** Namespaces that hold user-visible text. A literal that starts with one must exist in en.json. */
const NAMESPACES = [...new Set(Object.keys(messages).map((k) => k.split('.')[0]))];

/** Backend approval action ids that look like keys. They name a permission, not a UI string. */
const APPROVAL_ACTIONS = new Set(['cheques.deposit.early']);

/** Setting keys (the F02 catalogue, `tax.enabled` and the F17 tax settings). They name a setting, not a UI string. */
const SETTING_KEYS = new Set([
  'tax.enabled',
  'tax.price_basis',
  'tax.invoice_mode',
  'tax.effective_from',
]);

describe('i18n', () => {
  it('t() replaces {params} and leaves unknown keys visible', () => {
    expect(t('tabs.close', { title: 'Items' })).toBe('Close Items');
    expect(t('no.such.key')).toBe('no.such.key');
  });

  it('every i18n key referenced in source exists in en.json', () => {
    const missing = new Set<string>();
    const literal = new RegExp(`['"\`]((?:${NAMESPACES.join('|')})\\.[A-Za-z0-9_.]+)['"\`]`, 'g');
    for (const file of walk(SRC)) {
      const text = readFileSync(file, 'utf8');
      for (const m of text.matchAll(literal)) {
        const key = m[1] ?? '';
        if (!(key in messages) && !APPROVAL_ACTIONS.has(key) && !SETTING_KEYS.has(key))
          missing.add(`${key}  (${file.replace(SRC, 'src')})`);
      }
      for (const m of text.matchAll(/\bt\(\s*['"]([A-Za-z0-9_.]+)['"]/g)) {
        const key = m[1] ?? '';
        if (!(key in messages) && !APPROVAL_ACTIONS.has(key) && !SETTING_KEYS.has(key))
          missing.add(`${key}  (${file.replace(SRC, 'src')})`);
      }
    }
    expect([...missing]).toEqual([]);
  });

  it('keeps visible tile and role keys complete for every role and tile', () => {
    for (const role of ['OWNER', 'MANAGER', 'CASHIER', 'STOREKEEPER', 'ACCOUNTANT']) {
      expect(messages[`role.${role}`], role).toBeTruthy();
    }
    for (const tile of [
      'sales_today',
      'gross_profit',
      'receipts_today',
      'cheques_due',
      'low_stock',
      'negative_stock',
      'overdue_receivables',
      'payables_week',
      'receivables_total',
      'payables_total',
      'parked_drafts',
      'grn_drafts',
      'last_backup',
      'integrity',
    ]) {
      expect(messages[`tile.${tile}`], tile).toBeTruthy();
      if (tile !== 'sales_today')
        expect(messages[`tile.${tile}.hint`], `${tile}.hint`).toBeTruthy();
    }
  });
});
