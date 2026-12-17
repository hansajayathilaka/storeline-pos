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

/**
 * The report ids `sl-contract` serves (`ReportId::ALL`), read from the generated union so the
 * list cannot drift from the backend.
 */
const SERVED: ReportId[] = [
  ...readFileSync(resolve(process.cwd(), 'src/lib/api/generated/ReportId.ts'), 'utf8').matchAll(
    /"([a-z_]+)"/g,
  ),
].map((m) => m[1] as ReportId);

const messages = en as Record<string, string>;

function labelKeysOf(field: FilterField): string[] {
  switch (field.kind) {
    case 'date':
    case 'money':
      return [field.labelKey];
    case 'period':
      return ['report.filter.from', 'report.filter.to'];
    case 'compare':
      return ['report.filter.compareFrom', 'report.filter.compareTo'];
    case 'select':
      return [field.labelKey, field.allLabelKey];
    case 'choice':
      return [field.labelKey, ...field.choices.map((c) => c.labelKey)];
    case 'text':
      return [field.labelKey, field.placeholderKey];
    case 'number':
    case 'toggle':
      return [field.labelKey];
  }
}

describe('F18 catalogue', () => {
  it('serves the 66 catalogue reports of F18 batches A, B and C, the turnover levy and the voucher register', () => {
    expect(SERVED).toHaveLength(66);
  });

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
      // Backup history, the import report and the integrity check take no filters (F20, F22, F21).
      const noFilters = ['backup_history', 'import_report', 'integrity_check_report'];
      if (!noFilters.includes(id)) {
        expect(filterFields(id).length, `filters of ${id}`).toBeGreaterThan(0);
      }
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

  it('f18_ac_009_gives_every_accounts_and_system_report_an_available_catalogue_entry_with_its_permission', () => {
    const expected: [string, string, string[]][] = [
      ['trial_balance', 'accounts', ['gl.view']],
      ['profit_and_loss', 'accounts', ['reports.profit']],
      ['balance_sheet', 'accounts', ['reports.profit']],
      ['account_ledger', 'accounts', ['gl.view']],
      ['day_book', 'accounts', ['gl.view']],
      ['voucher_register', 'accounts', ['gl.view']],
      ['cash_book', 'accounts', ['gl.view']],
      ['bank_book', 'accounts', ['gl.view']],
      ['bank_reconciliation_report', 'accounts', ['gl.view']],
      ['monthly_comparison', 'accounts', ['gl.view']],
      ['tax_output', 'accounts', ['gl.view']],
      ['tax_input', 'accounts', ['gl.view']],
      ['tax_summary', 'accounts', ['gl.view']],
      ['audit_log', 'system', ['audit.view']],
      ['backup_history', 'system', ['backup.run']],
      ['import_report', 'system', ['settings.view']],
      ['integrity_check_report', 'system', ['settings.view']],
    ];
    for (const [id, group, permission] of expected) {
      const def = findReport(id);
      expect(def?.available, id).toBe(true);
      expect(def?.group, id).toBe(group);
      expect(def?.permission, id).toEqual(permission);
    }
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
