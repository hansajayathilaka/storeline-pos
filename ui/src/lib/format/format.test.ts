import { describe, expect, it } from 'vitest';
import {
  addDays,
  formatAmount,
  formatDate,
  formatMoney,
  formatPct,
  formatQty,
  formatTimestamp,
  isValidYmd,
  parseDateInput,
  parseMoney,
  parsePct,
  parseQty,
} from './index';

const ok = (v: number) => ({ ok: true, value: v });

describe('money (NFR-LOC-001, ui-prototype §4 MoneyInput)', () => {
  it('formats integer cents with grouping and Rs prefix', () => {
    expect(formatMoney(123450)).toBe('Rs 1,234.50');
    expect(formatMoney(0)).toBe('Rs 0.00');
    expect(formatAmount(5)).toBe('0.05');
    expect(formatAmount(100000000)).toBe('1,000,000.00');
  });
  it('shows negatives with a minus sign, not brackets', () => {
    expect(formatMoney(-50000)).toBe('-Rs 500.00');
    expect(formatAmount(-123456)).toBe('-1,234.56');
  });
  it('parses the accepted spellings to cents', () => {
    for (const s of ['1250', '1,250', '1250.0', '1,250.00', 'Rs 1,250'])
      expect(parseMoney(s), s).toEqual(ok(125000));
    expect(parseMoney('1250.5')).toEqual(ok(125050));
    expect(parseMoney('1,250.50')).toEqual(ok(125050));
    expect(parseMoney('.5')).toEqual(ok(50));
  });
  it('rejects more than 2 decimals, letters and bad grouping', () => {
    expect(parseMoney('1.234')).toEqual({ ok: false, reason: 'too_many_decimals' });
    expect(parseMoney('12a')).toEqual({ ok: false, reason: 'format' });
    expect(parseMoney('1,25,0')).toEqual({ ok: false, reason: 'format' });
    expect(parseMoney('')).toEqual({ ok: false, reason: 'empty' });
    expect(parseMoney('-5')).toEqual({ ok: false, reason: 'negative' });
    expect(parseMoney('-5', { allowNegative: true })).toEqual(ok(-500));
  });
  it('round-trips without drift', () => {
    for (const c of [1, 99, 100, 123456789, 99999999])
      expect(parseMoney(formatAmount(c))).toEqual(ok(c));
  });
});

describe('quantity (thousandths)', () => {
  it('drops trailing zeros', () => {
    expect(formatQty(2000)).toBe('2');
    expect(formatQty(1500)).toBe('1.5');
    expect(formatQty(250)).toBe('0.25');
    expect(formatQty(-1000)).toBe('-1');
    expect(formatQty(1234567)).toBe('1,234.567');
  });
  it('parses up to 3 decimals', () => {
    expect(parseQty('2')).toEqual(ok(2000));
    expect(parseQty('1.5')).toEqual(ok(1500));
    expect(parseQty('0.001')).toEqual(ok(1));
    expect(parseQty('1.2345')).toEqual({ ok: false, reason: 'too_many_decimals' });
  });
  it('f04_fr_003_refuses_decimals_when_the_unit_does_not_allow_them', () => {
    expect(parseQty('2.5', { allowDecimals: false })).toEqual({
      ok: false,
      reason: 'decimals_not_allowed',
    });
    expect(parseQty('2.0', { allowDecimals: false })).toEqual(ok(2000));
  });
});

describe('percent (basis points)', () => {
  it('formats and parses', () => {
    expect(formatPct(1250)).toBe('12.5%');
    expect(formatPct(1000)).toBe('10%');
    expect(formatPct(5)).toBe('0.05%');
    expect(parsePct('12.5')).toEqual(ok(1250));
    expect(parsePct('10%')).toEqual(ok(1000));
    expect(parsePct('12.345')).toEqual({ ok: false, reason: 'too_many_decimals' });
  });
});

describe('dates (NFR-LOC-002)', () => {
  const today = '2026-12-12';
  it('shows dd-mm-yyyy', () => {
    expect(formatDate('2026-03-05')).toBe('05-03-2026');
    expect(formatDate(null)).toBe('');
  });
  it('accepts ddmmyy, dd-mm-yy, dd-mm-yyyy', () => {
    for (const s of ['051226', '05-12-26', '05-12-2026', '5/12/2026', '05122026']) {
      expect(parseDateInput(s, today), s).toEqual({ ok: true, value: '2026-12-05' });
    }
  });
  it('accepts t, +n and -n relative to the business date', () => {
    expect(parseDateInput('t', today)).toEqual({ ok: true, value: today });
    expect(parseDateInput('-1', today)).toEqual({ ok: true, value: '2026-12-11' });
    expect(parseDateInput('+30', today)).toEqual({ ok: true, value: '2027-01-11' });
  });
  it('refuses impossible dates and junk', () => {
    expect(parseDateInput('310226', today)).toEqual({ ok: false, reason: 'invalid' });
    expect(parseDateInput('abc', today)).toEqual({ ok: false, reason: 'format' });
    expect(parseDateInput(' ', today)).toEqual({ ok: false, reason: 'empty' });
  });
  it('handles leap years and month ends', () => {
    expect(isValidYmd('2028-02-29')).toBe(true);
    expect(isValidYmd('2027-02-29')).toBe(false);
    expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
  });
  it('shows UTC timestamps in Colombo time (NFR-LOC-003)', () => {
    expect(formatTimestamp('2026-12-11T20:30:00Z')).toBe('12-12-2026 02:00');
  });
});
