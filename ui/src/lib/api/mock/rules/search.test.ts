import { describe, expect, it } from 'vitest';
import { buildSeed } from '../db';
import { vehiclesOf } from '../seed/items';
import { rankItem } from './search';

const db = buildSeed('2026-12-12');
const find = (code: string) => {
  const it = db.items.find((i) => i.code === code);
  if (!it) throw new Error(code);
  return it;
};

describe('item search ranking (PA-08)', () => {
  it('pa_08_exact_code_outranks_prefix_and_words', () => {
    const oil = find('MOIL 4T2050 01');
    expect(rankItem(oil, 'moil 4t2050 01', vehiclesOf(oil))).toBe(0);
    expect(rankItem(oil, 'MOIL 4T20', vehiclesOf(oil))).toBe(2);
    expect(rankItem(oil, 'oil 4t', vehiclesOf(oil))).toBe(4);
  });

  it('pa_08_barcode_is_second', () => {
    const withCode = db.items.find((i) => i.barcodes.length > 0);
    expect(withCode).toBeDefined();
    if (withCode)
      expect(rankItem(withCode, withCode.barcodes[0] ?? '', vehiclesOf(withCode))).toBe(1);
  });

  it('pa_08_words_match_prefixes_so_chain_disc_finds_discover_kit', () => {
    const kit = find('MCHN DI125 01');
    expect(rankItem(kit, 'chain disc', vehiclesOf(kit))).toBe(4);
    expect(rankItem(kit, 'chain pulsar', vehiclesOf(kit))).toBeNull();
  });
});
