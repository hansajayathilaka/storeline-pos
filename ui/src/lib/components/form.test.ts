import { describe, expect, it } from 'vitest';
import {
  firstMissing,
  flag,
  initialValues,
  num,
  optional,
  optionalId,
  text,
  type FormField,
} from './form';

const field = (name: string, over: Partial<FormField> = {}): FormField => ({
  name,
  label: name,
  type: 'text',
  ...over,
});

describe('form helpers', () => {
  it('starts every field with a value of its type and keeps given zero and false values', () => {
    const fields = [
      field('a'),
      field('b', { type: 'money' }),
      field('c', { type: 'check' }),
      field('d', { type: 'check' }),
      field('e', { type: 'int' }),
    ];
    expect(initialValues(fields, { d: false, e: 0, other: 'x' })).toEqual({
      a: '',
      b: 0,
      c: false,
      d: false,
      e: 0,
    });
  });

  it('finds the first empty required field among the shown ones', () => {
    const fields = [
      field('hidden', { required: true, when: (v) => v.kind === 'X' }),
      field('free'),
      field('amount', { type: 'money', required: true }),
      field('name', { required: true }),
    ];
    const values = { hidden: '', free: '', amount: -1, name: ' ', kind: 'Y' };
    expect(firstMissing(fields, values)?.name).toBe('amount');
    expect(firstMissing(fields, { ...values, amount: 1 })?.name).toBe('name');
    expect(firstMissing(fields, { ...values, amount: 1, name: 'n' })).toBeUndefined();
    expect(firstMissing(fields, { ...values, kind: 'X' })?.name).toBe('hidden');
  });

  it('leaves empty optional values out of a request instead of sending empty text or id 0', () => {
    const values = { note: '  hi ', blank: '   ', id: '7', none: '' };
    expect(optional(values, 'note')).toEqual({ note: 'hi' });
    expect(optional(values, 'blank')).toEqual({});
    expect(optionalId(values, 'id')).toEqual({ id: 7 });
    expect(optionalId(values, 'none')).toEqual({});
  });

  it('reads text, numbers and flags', () => {
    const values = { s: ' a ', n: '80', c: true, t: 'true' };
    expect(text(values, 's')).toBe('a');
    expect(text(values, 'missing')).toBe('');
    expect(num(values, 'n')).toBe(80);
    expect(flag(values, 'c')).toBe(true);
    expect(flag(values, 't')).toBe(false);
  });
});
