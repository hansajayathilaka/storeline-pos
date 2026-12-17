import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { TaxCode } from '../api/types';

const { api } = vi.hoisted(() => ({
  api: {
    tax: { settings: vi.fn(), codes: vi.fn() },
  },
}));
vi.mock('../api/client', () => ({ api }));

import {
  TAX_STATUSES,
  defaultLineTaxCode,
  lineTaxCodeChoices,
  partyTaxNoToSend,
  partyTaxProblem,
} from './partyTax';
import { taxFields } from './taxFields.svelte';

function code(id: number, codeName: string, kind: string, active = true): TaxCode {
  return {
    id,
    code: codeName,
    name: codeName,
    kind,
    recoverable: true,
    is_active: active,
    rates: [],
  } as unknown as TaxCode;
}

const CODES: TaxCode[] = [
  code(1, 'VAT', 'STANDARD'),
  code(2, 'ZERO', 'ZERO_RATED'),
  code(3, 'EXEMPT', 'EXEMPT'),
  code(4, 'OLD', 'STANDARD', false),
  code(5, 'LEVY', 'TURNOVER_LEVY'),
];

describe('F17-FR-004 item default tax code choices', () => {
  it('f17_fr_004_item_tax_code_choices_are_active_line_codes', () => {
    expect(lineTaxCodeChoices(CODES, null).map((c) => c.code)).toEqual(['VAT', 'ZERO', 'EXEMPT']);
  });

  it('f17_fr_004_item_keeps_its_inactive_current_code_in_the_choices', () => {
    expect(lineTaxCodeChoices(CODES, 4).map((c) => c.code)).toEqual([
      'VAT',
      'ZERO',
      'EXEMPT',
      'OLD',
    ]);
  });

  it('f17_fr_004_new_item_starts_with_the_first_active_standard_code', () => {
    expect(defaultLineTaxCode(CODES)).toBe(1);
    expect(defaultLineTaxCode(CODES.filter((c) => c.kind !== 'STANDARD'))).toBeNull();
  });
});

describe('F17-FR-004 party tax status', () => {
  it('f17_fr_004_registered_party_needs_a_tax_number', () => {
    expect(partyTaxProblem('REGISTERED', '')).toBe('tax.party.taxNoRequired');
    expect(partyTaxProblem('REGISTERED', '   ')).toBe('tax.party.taxNoRequired');
    expect(partyTaxProblem('REGISTERED', 'TIN-1')).toBeNull();
  });

  it('f17_fr_004_unregistered_and_exempt_need_no_number', () => {
    expect(partyTaxProblem('UNREGISTERED', '')).toBeNull();
    expect(partyTaxProblem('EXEMPT', '')).toBeNull();
  });

  it('f17_fr_004_only_a_registered_party_sends_its_number', () => {
    expect(partyTaxNoToSend('REGISTERED', ' TIN-2 ')).toBe('TIN-2');
    expect(partyTaxNoToSend('EXEMPT', 'TIN-2')).toBe('');
    expect(partyTaxNoToSend('UNREGISTERED', 'TIN-2')).toBe('');
  });

  it('f17_fr_004_the_three_statuses_in_order', () => {
    expect([...TAX_STATUSES]).toEqual(['REGISTERED', 'UNREGISTERED', 'EXEMPT']);
  });
});

describe('F17-FR-001 tax fields show only while tax is on', () => {
  beforeEach(() => {
    api.tax.settings.mockReset();
    api.tax.codes.mockReset();
  });

  it('f17_fr_001_tax_off_loads_no_codes', async () => {
    api.tax.settings.mockResolvedValue({ enabled: false });
    await taxFields.load();
    expect(taxFields.enabled).toBe(false);
    expect(taxFields.codes).toEqual([]);
    expect(api.tax.codes).not.toHaveBeenCalled();
  });

  it('f17_fr_001_tax_on_loads_the_codes', async () => {
    api.tax.settings.mockResolvedValue({ enabled: true });
    api.tax.codes.mockResolvedValue({ codes: CODES });
    await taxFields.load();
    expect(taxFields.enabled).toBe(true);
    expect(taxFields.codes).toHaveLength(CODES.length);
  });

  it('f17_fr_001_a_refused_settings_read_reads_as_tax_off', async () => {
    api.tax.settings.mockRejectedValue(new Error('FORBIDDEN'));
    await taxFields.load();
    expect(taxFields.enabled).toBe(false);
    expect(taxFields.codes).toEqual([]);
  });
});
