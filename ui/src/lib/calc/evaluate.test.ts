import { describe, expect, it } from 'vitest';
import { evaluate } from './evaluate';

describe('calculator (F9)', () => {
  it('adds money without floating point drift', () => {
    expect(evaluate('0.1+0.2')).toEqual({ ok: true, value: '0.3' });
    expect(evaluate('1,250.50 + 49.50')).toEqual({ ok: true, value: '1300' });
  });
  it('respects precedence and brackets', () => {
    expect(evaluate('2+3*4')).toEqual({ ok: true, value: '14' });
    expect(evaluate('(2+3)*4')).toEqual({ ok: true, value: '20' });
    expect(evaluate('-5*-2')).toEqual({ ok: true, value: '10' });
  });
  it('divides with half-up rounding at 4 decimals', () => {
    expect(evaluate('10/3')).toEqual({ ok: true, value: '3.3333' });
    expect(evaluate('2/3')).toEqual({ ok: true, value: '0.6667' });
    expect(evaluate('450*1.35')).toEqual({ ok: true, value: '607.5' });
  });
  it('reports errors instead of throwing', () => {
    expect(evaluate('')).toEqual({ ok: false, reason: 'empty' });
    expect(evaluate('5/0')).toEqual({ ok: false, reason: 'divide_by_zero' });
    expect(evaluate('5+')).toEqual({ ok: false, reason: 'syntax' });
    expect(evaluate('abc')).toEqual({ ok: false, reason: 'syntax' });
    expect(evaluate('(1+2')).toEqual({ ok: false, reason: 'syntax' });
  });
});
