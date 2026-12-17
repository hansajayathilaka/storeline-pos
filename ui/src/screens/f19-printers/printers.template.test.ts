import { describe, expect, it } from 'vitest';
import type { DocumentTemplate } from '../../lib/api/contract/p1';
import {
  formFromTemplate,
  formProblems,
  sourceFromForm,
  type TemplateForm,
} from './printers.template';

const tpl: DocumentTemplate = {
  id: 1,
  doc_type: 'SALES_INVOICE',
  printer_kind: 'DOT_MATRIX',
  name: 'Invoice · 100-column dot-matrix',
  version: 3,
  is_default: true,
  source: {
    columns: 100,
    lines_per_page: 30,
    footer: 'Goods sold are not returnable after 7 days',
    show: { customer_address: true, cashier: true, make: false },
  },
};

function form(over: Partial<TemplateForm> = {}): TemplateForm {
  return { ...formFromTemplate(tpl, 'SALES_INVOICE', 'DOT_MATRIX'), ...over };
}

describe('template editor form (F19-FR-007)', () => {
  it('reads the saved options from the template source', () => {
    const f = formFromTemplate(tpl, 'SALES_INVOICE', 'DOT_MATRIX');
    expect(f.columns).toBe(100);
    expect(f.lines_per_page).toBe(30);
    expect(f.footer).toBe('Goods sold are not returnable after 7 days');
    expect(f.show.make).toBe(false);
    expect(f.show.customer_address).toBe(true);
  });

  it('starts a new template with the kind asked for and the signature/page flags off', () => {
    const f = formFromTemplate(null, 'GRN', 'A4');
    expect(f.printer_kind).toBe('A4');
    expect(f.doc_type).toBe('GRN');
    expect(f.name).toBe('');
    expect(f.show.signature_lines).toBe(false);
  });

  it('saves only the options the editor sets, and trims the footer', () => {
    const source = sourceFromForm(form({ footer: '  Thank you  ', lines_per_page: null }));
    expect(source).toEqual({
      columns: 100,
      footer: 'Thank you',
      show: {
        customer_address: true,
        cashier: true,
        make: false,
        signature_lines: false,
        page_numbers: false,
      },
    });
    expect(source).not.toHaveProperty('lines_per_page');
  });

  it('drops lines per page for a thermal layout', () => {
    const source = sourceFromForm(
      form({ printer_kind: 'THERMAL', columns: 48, lines_per_page: 30 }),
    );
    expect(source).not.toHaveProperty('lines_per_page');
    expect(source.columns).toBe(48);
  });

  it('refuses a name that is blank or too long, with a message at the field', () => {
    expect(formProblems(form({ name: '   ' }))).toEqual([
      { key: 'printers.tpl.nameRequired', field: 'name' },
    ]);
    expect(formProblems(form({ name: 'x'.repeat(61) }))[0]?.key).toBe('printers.tpl.nameLong');
  });

  it('refuses columns the kind does not allow and lines outside 10 to 80', () => {
    expect(formProblems(form({ columns: 42 })).map((p) => p.field)).toEqual(['columns']);
    expect(formProblems(form({ lines_per_page: 9 })).map((p) => p.field)).toEqual([
      'lines_per_page',
    ]);
    expect(formProblems(form({ lines_per_page: 80 }))).toEqual([]);
  });

  it('refuses a footer with control characters or over 200 characters', () => {
    expect(formProblems(form({ footer: 'line\nbreak' })).map((p) => p.field)).toEqual(['footer']);
    expect(formProblems(form({ footer: 'a'.repeat(201) })).map((p) => p.field)).toEqual(['footer']);
    expect(formProblems(form({ footer: 'a'.repeat(200) }))).toEqual([]);
  });
});
