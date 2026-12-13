import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { InvoiceLine } from '../api/types';
import { ui } from '../shell/ui.svelte';
import LineGrid from './LineGrid.svelte';

function line(no: number, code: string): InvoiceLine {
  return {
    line_no: no,
    item_id: no,
    item_code: code,
    description: `${code} description`,
    qty: 1000,
    unit: 'Nos',
    unit_price: 10000,
    discount_bp: 0,
    discount_amount: 0,
    net_unit_price: 10000,
    amount: 10000,
  };
}

function renderGrid(extra: Record<string, unknown> = {}) {
  const props = {
    lines: [line(1, 'ITEM1'), line(2, 'ITEM2')],
    meta: {},
    onqty: vi.fn(),
    onprice: vi.fn(),
    ondiscount: vi.fn(),
    oninsert: vi.fn(),
    ondelete: vi.fn(),
    onend: vi.fn(),
    allowDecimals: () => false,
    canSeeCost: false,
    ...extra,
  };
  return { props, ...render(LineGrid, props) };
}

describe('LineGrid keyboard contract (ui-prototype §4)', () => {
  it('Enter moves right through qty, price and discount, then to the next row', async () => {
    const { props } = renderGrid();
    const qty1 = screen.getByLabelText('Quantity for ITEM1');
    const price1 = screen.getByLabelText('Price for ITEM1');
    const disc1 = screen.getByLabelText('Discount for ITEM1');
    const qty2 = screen.getByLabelText('Quantity for ITEM2');

    await fireEvent.focus(qty1);
    await fireEvent.keyDown(qty1, { key: 'Enter' });
    expect(document.activeElement).toBe(price1);

    await fireEvent.keyDown(price1, { key: 'Enter' });
    expect(document.activeElement).toBe(disc1);

    await fireEvent.keyDown(disc1, { key: 'Enter' });
    expect(document.activeElement).toBe(qty2);

    await fireEvent.keyDown(qty2, { key: 'Enter' });
    await fireEvent.keyDown(screen.getByLabelText('Price for ITEM2'), { key: 'Enter' });
    await fireEvent.keyDown(screen.getByLabelText('Discount for ITEM2'), { key: 'Enter' });
    expect(props.onend).toHaveBeenCalledOnce();
  });

  it('↑↓ move between rows in the same column', async () => {
    renderGrid();
    const qty1 = screen.getByLabelText('Quantity for ITEM1');
    const qty2 = screen.getByLabelText('Quantity for ITEM2');
    await fireEvent.focus(qty2);
    await fireEvent.keyDown(qty2, { key: 'ArrowUp' });
    expect(document.activeElement).toBe(qty1);
    await fireEvent.keyDown(qty1, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(qty2);
  });

  it('Ins asks the screen to add a row', async () => {
    const { props } = renderGrid();
    const price = screen.getByLabelText('Price for ITEM2');
    await fireEvent.focus(price);
    await fireEvent.keyDown(price, { key: 'Insert' });
    expect(props.oninsert).toHaveBeenCalledWith(1);
  });

  it('Ctrl+Del deletes the current row after a confirm defaulting to No', async () => {
    const { props } = renderGrid();
    const qty = screen.getByLabelText('Quantity for ITEM2');
    await fireEvent.focus(qty);
    await fireEvent.keyDown(qty, { key: 'Delete', ctrlKey: true });
    expect(ui.confirmRequest?.defaultYes).toBe(false);
    ui.confirmRequest?.resolve(true);
    await waitFor(() => expect(props.ondelete).toHaveBeenCalledWith(2));
  });
});
