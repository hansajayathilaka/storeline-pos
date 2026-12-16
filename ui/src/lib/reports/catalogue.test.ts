// F18 catalogue checks: the reports the viewer marks available are the ones the backend serves, every
// title and filter label is an i18n key that exists, and every report key the backend builds (read from
// the Rust sources) is translated. A new report that misses a label fails here, not on a user's screen.
import { readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import en from '../i18n/en.json';
import type { ReportId } from '../api/types';
import { REPORTS, findReport } from './catalogue';
import { filterFields, type FilterField } from './filters';

/** The report ids `sl-contract` serves (`ReportId::ALL`). */
const SERVED: ReportId[] = [
  'daily_sales_summary',
  'invoice_register',
  'stock_valuation',
  'receivables_ageing',
  'sales_by_item',
  'sales_by_category',
  'sales_by_make',
  'sales_by_customer',
  'sales_by_salesperson',
  'gross_profit_by_invoice',
  'sales_returns',
  'quotations',
  'insurance_bills',
  'price_override_log',
  'grn_register',
  'purchases_by_supplier',
  'purchases_by_item',
  'purchases_by_category',
  'purchase_returns',
  'price_change',
];

const messages = en as Record<string, string>;

function labelKeysOf(field: FilterField): string[] {
  switch (field.kind) {
    case 'date':
      return [field.labelKey];
    case 'period':
      return ['report.filter.from', 'report.filter.to'];
    case 'select':
      return [field.labelKey, field.allLabelKey];
    case 'choice':
      return [field.labelKey, ...field.choices.map((c) => c.labelKey)];
    case 'text':
      return [field.labelKey, field.placeholderKey];
  }
}

describe('F18 catalogue', () => {
  it('marks available exactly the reports the backend serves', () => {
    const available = REPORTS.filter((r) => r.available)
      .map((r) => r.id)
      .sort();
    expect(available).toEqual([...SERVED].sort());
  });

  it('gives every available report a title and filter panel', () => {
    for (const id of SERVED) {
      const def = findReport(id);
      expect(def, id).toBeDefined();
      expect(messages[def!.titleKey], `title of ${id}`).toBeTypeOf('string');
      expect(filterFields(id).length, `filters of ${id}`).toBeGreaterThan(0);
    }
  });

  it('translates every label of every filter panel', () => {
    for (const id of SERVED) {
      for (const field of filterFields(id)) {
        for (const key of labelKeysOf(field)) {
          expect(messages[key], `${key} in ${id}`).toBeTypeOf('string');
        }
      }
    }
  });

  it('translates every report key the backend builds', () => {
    // Vitest runs from the ui folder; the backend sources are beside it.
    const root = resolve(process.cwd(), '../crates/sl-app/src');
    const files = [
      resolve(root, 'reports.rs'),
      ...readdirSync(resolve(root, 'reports'))
        .filter((f) => f.endsWith('.rs'))
        .map((f) => resolve(root, 'reports', f)),
    ];
    // Literal keys only: a key built at run time (`report.reason.{code}`) has a `{` and is skipped.
    const pattern = /"((?:report|rep)\.[A-Za-z0-9_.]*[A-Za-z0-9])"/g;
    const missing: string[] = [];
    for (const file of files) {
      const source = readFileSync(file, 'utf8');
      for (const match of source.matchAll(pattern)) {
        const key = match[1] ?? '';
        if (messages[key] === undefined) missing.push(`${key} (${file})`);
      }
    }
    expect(missing).toEqual([]);
  });

  it('gives the sales return reason and the quotation status their translated choices', () => {
    const reasons = filterFields('sales_returns').find((f) => f.kind === 'choice');
    expect(reasons?.kind === 'choice' && reasons.choices.map((c) => c.value)).toEqual([
      '',
      'WRONG_PART',
      'DEFECTIVE',
      'NOT_NEEDED',
      'WARRANTY',
      'OTHER',
    ]);
    for (const code of ['DRAFT', 'ISSUED', 'CONVERTED', 'CANCELLED']) {
      expect(messages[`report.status.${code}`]).toBeTypeOf('string');
    }
  });
});
