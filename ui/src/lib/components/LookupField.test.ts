import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import LookupField, { type LookupOption } from './LookupField.svelte';

const ITEMS: LookupOption[] = [
  { id: 1, code: 'BULB-1', description: 'Tail lamp bulb' },
  { id: 2, code: 'SHOE-2', description: 'Brake shoe set' },
];

/** A lookup whose search answers after `delay` ms. */
function setup(delay = 5) {
  const onpick = vi.fn();
  const search = (q: string) =>
    new Promise<LookupOption[]>((resolve) =>
      setTimeout(() => resolve(ITEMS.filter((i) => i.code.startsWith(q.toUpperCase()))), delay),
    );
  render(LookupField, { label: 'Item', search, onpick });
  const input = screen.getByRole<HTMLInputElement>('combobox', { name: 'Item' });
  const type = (value: string) => fireEvent.input(input, { target: { value } });
  const enter = () => fireEvent.keyDown(input, { key: 'Enter' });
  const picked = () => onpick.mock.calls.map(([o]) => (o as LookupOption).code);
  return { input, type, enter, picked };
}

describe('LookupField: codes entered quickly (barcode scanner)', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('no late list opens for a code that was already picked', async () => {
    const { input, type, enter, picked } = setup();
    await type('BULB-1');
    await enter();
    await vi.advanceTimersByTimeAsync(500);
    expect(picked()).toEqual(['BULB-1']);
    expect(input.value).toBe('');
    expect(screen.queryByRole('listbox')).toBeNull();
  });

  it('Enter never picks from the list of the text before', async () => {
    const { type, enter, picked } = setup();
    await type('BULB');
    await vi.advanceTimersByTimeAsync(200);
    expect(screen.getByRole('listbox')).toBeInTheDocument();
    await type('SHOE-2');
    await enter();
    await vi.advanceTimersByTimeAsync(500);
    expect(picked()).toEqual(['SHOE-2']);
  });

  it('a slow search does not lose the item, nor a second code typed meanwhile', async () => {
    const { type, enter, picked } = setup(400);
    await type('BULB-1');
    await enter();
    await vi.advanceTimersByTimeAsync(200);
    await type('SHOE-2');
    await enter();
    await vi.advanceTimersByTimeAsync(1000);
    expect(picked()).toEqual(['BULB-1', 'SHOE-2']);
  });

  it('text that finds nothing stays in the field', async () => {
    const { input, type, enter, picked } = setup();
    await type('XYZ');
    await enter();
    await vi.advanceTimersByTimeAsync(500);
    expect(picked()).toEqual([]);
    expect(input.value).toBe('XYZ');
  });
});
