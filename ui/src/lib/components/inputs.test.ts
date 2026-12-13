import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import DateInput from './DateInput.svelte';
import DiscountInput from './DiscountInput.svelte';
import MoneyInput from './MoneyInput.svelte';
import PercentInput from './PercentInput.svelte';
import QtyInput from './QtyInput.svelte';

describe('MoneyInput (ui-prototype §4)', () => {
  it('formats cents, parses the accepted spellings and shows an error for letters', async () => {
    const onchange = vi.fn();
    render(MoneyInput, { value: 125050, onchange, label: 'Amount' });
    const input = screen.getByLabelText('Amount') as HTMLInputElement;
    expect(input.value).toBe('1,250.50');
    await fireEvent.input(input, { target: { value: '1250' } });
    expect(onchange).toHaveBeenLastCalledWith(125000);
    await fireEvent.input(input, { target: { value: '12a' } });
    expect(await screen.findByRole('alert')).toHaveTextContent('Check the number');
    expect(onchange).toHaveBeenLastCalledWith(125000);
  });

  it('blur shows two decimals and Esc restores the previous value', async () => {
    const onchange = vi.fn();
    render(MoneyInput, { value: 1000, onchange, label: 'Amount' });
    const input = screen.getByLabelText('Amount') as HTMLInputElement;
    await fireEvent.focus(input);
    await fireEvent.input(input, { target: { value: '50' } });
    await fireEvent.blur(input);
    expect(input.value).toBe('50.00');
    await fireEvent.focus(input);
    await fireEvent.input(input, { target: { value: '99' } });
    await fireEvent.keyDown(input, { key: 'Escape' });
    expect(onchange).toHaveBeenLastCalledWith(5000);
    expect(input.value).toBe('50.00');
  });
});

describe('QtyInput', () => {
  it('parses thousandths and refuses decimals for whole-number units', async () => {
    const onchange = vi.fn();
    render(QtyInput, { value: 1000, onchange, allowDecimals: false, label: 'Qty' });
    const input = screen.getByLabelText('Qty') as HTMLInputElement;
    expect(input.value).toBe('1');
    await fireEvent.input(input, { target: { value: '2' } });
    expect(onchange).toHaveBeenLastCalledWith(2000);
    await fireEvent.input(input, { target: { value: '2.5' } });
    expect(await screen.findByRole('alert')).toHaveTextContent('whole numbers');
  });
});

describe('PercentInput and DiscountInput', () => {
  it('parses percent to basis points', async () => {
    const onchange = vi.fn();
    render(PercentInput, { value: 0, onchange, label: 'Percent' });
    const input = screen.getByLabelText('Percent') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: '12.5' } });
    expect(onchange).toHaveBeenLastCalledWith(1250);
  });

  it('pa_05_10_percent_is_percent_and_plain_50_is_amount_per_unit', async () => {
    const onchange = vi.fn();
    render(DiscountInput, { bp: 0, amount: 0, onchange, label: 'Discount' });
    const input = screen.getByLabelText('Discount') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: '10%' } });
    await fireEvent.blur(input);
    expect(onchange).toHaveBeenLastCalledWith(1000, 0);

    await fireEvent.input(input, { target: { value: '50' } });
    await fireEvent.blur(input);
    expect(onchange).toHaveBeenLastCalledWith(0, 5000);
  });
});

describe('DateInput (NFR-LOC-002)', () => {
  it('accepts ddmmyy and refuses a future date', async () => {
    const onchange = vi.fn();
    render(DateInput, {
      value: '2026-12-12',
      businessDate: '2026-12-12',
      onchange,
      label: 'Date',
    });
    const input = screen.getByLabelText('Date') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: '051226' } });
    await fireEvent.blur(input);
    expect(onchange).toHaveBeenLastCalledWith('2026-12-05');

    await fireEvent.input(input, { target: { value: '01012027' } });
    await fireEvent.blur(input);
    expect(await screen.findByRole('alert')).toHaveTextContent('Future dates');
  });

  it('allows a future cheque date when asked', async () => {
    const onchange = vi.fn();
    render(DateInput, {
      value: '2026-12-12',
      businessDate: '2026-12-12',
      allowFuture: true,
      onchange,
      label: 'Cheque date',
    });
    const input = screen.getByLabelText('Cheque date') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: '01012027' } });
    await fireEvent.blur(input);
    expect(onchange).toHaveBeenLastCalledWith('2027-01-01');
  });
});
