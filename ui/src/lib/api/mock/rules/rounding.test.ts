import { describe, expect, it } from 'vitest';
import { marginBpOf, priceFromMargin, retailRound } from './rounding';

describe('retail rounding (data-conventions §2)', () => {
  it('f13_ac_001_cost_450_margin_35_selling_605', () => {
    // Price 500, discount 10 % -> cost 450.00; 607.5 -> 607 -> 605.
    expect(priceFromMargin(45000, 3500)).toBe(60500);
  });

  it('f13_ac_002_cost_120_margin_25_selling_150', () => {
    expect(priceFromMargin(12000, 2500)).toBe(15000);
  });

  it('f13_ac_002_cost_101_margin_30_selling_130', () => {
    expect(retailRound(13130)).toBe(13000);
    expect(priceFromMargin(10100, 3000)).toBe(13000);
  });

  it('data_conventions_retail_rounding_digit_bands', () => {
    expect(retailRound(10300)).toBe(10000); // 103 -> 100
    expect(retailRound(10400)).toBe(10500); // 104 -> 105
    expect(retailRound(10700)).toBe(10500); // 107 -> 105
    expect(retailRound(10800)).toBe(11000); // 108 -> 110
    expect(retailRound(10900)).toBe(11000);
  });

  it('data_conventions_retail_rounding_leaves_small_prices', () => {
    expect(retailRound(850)).toBe(850);
    expect(retailRound(1000)).toBe(1000);
  });

  it('margin_bp_round_trips', () => {
    expect(marginBpOf(120000, 145000)).toBe(2083);
  });
});
