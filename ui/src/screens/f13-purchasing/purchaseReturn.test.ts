import { describe, expect, it } from 'vitest';
import { returnLines } from './purchaseReturn';

const line = (grn_line_id: number, item_id: number, returnable_qty: number) => ({
  grn_line_id,
  item_id,
  returnable_qty,
  qty: returnable_qty,
});

describe('purchase return lines (F13-FR-020)', () => {
  it('sends only the lines with a quantity, against their GRN line', () => {
    const out = returnLines(
      [{ item_id: 5, item_code: 'A', qty: 2000 }],
      [line(1, 4, 9000), line(2, 5, 3000)],
    );
    expect(out).toEqual({ ok: true, lines: [{ grn_line_id: 2, item_id: 5, qty: 2000 }] });
  });

  it('fills an item received on two lines in line order', () => {
    const out = returnLines(
      [
        { item_id: 5, item_code: 'A', qty: 1000 },
        { item_id: 5, item_code: 'A', qty: 3000 },
      ],
      [line(1, 5, 2500), line(2, 5, 4000)],
    );
    expect(out).toEqual({
      ok: true,
      lines: [
        { grn_line_id: 1, item_id: 5, qty: 2500 },
        { grn_line_id: 2, item_id: 5, qty: 1500 },
      ],
    });
  });

  it('refuses more than can still be returned and names the item', () => {
    expect(returnLines([{ item_id: 5, item_code: 'A', qty: 3000 }], [line(1, 5, 1000)])).toEqual({
      ok: false,
      item_code: 'A',
      returnable: 1000,
    });
    expect(returnLines([{ item_id: 6, item_code: 'B', qty: 1 }], [])).toMatchObject({
      ok: false,
      returnable: 0,
    });
  });
});
