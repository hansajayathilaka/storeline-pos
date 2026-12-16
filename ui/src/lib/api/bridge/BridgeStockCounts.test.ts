// BridgeTransport tests for F05 stock counts (normal and opening) and stock adjustments (slice 8). Each
// count and adjustment command is checked against the backend calls it makes, the shape it sends and the
// shape it returns. A post reads the whole count back; a category name that matches nothing is refused
// before any call; a negative-stock refusal carries its warnings through to the screen.
import { describe, expect, it } from 'vitest';
import { ApiFault } from '../transport';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend, backendError, backendRef, backendWarning } from './testing';
import type { BackendResponse } from './backend';
import type {
  StockAdjustment,
  StockAdjustmentPostResult,
  StockCount,
  StockCountPostResult,
  StockCountVariance,
} from '../contract/inventory';

const NEW_ID = 'req-c-1';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => NEW_ID);
}

type BDetail = BackendResponse<'stock_count_get'>;

function backendCountHeader(over: Partial<BDetail['count']> = {}): BDetail['count'] {
  return {
    id: 5,
    number: null,
    mode: 'NORMAL',
    status: 'COUNTING',
    business_date: '2026-12-16',
    scope: { item_ids: [] },
    zero_uncounted: false,
    note: null,
    line_count: 1,
    counted_count: 0,
    created_at: '2026-12-16T08:00:00Z',
    posted_at: null,
    row_version: 1,
    ...over,
  };
}

function backendCountLine(over: Partial<BDetail['lines'][number]> = {}): BDetail['lines'][number] {
  return {
    id: 51,
    line_no: 1,
    item_id: 7,
    item_code: 'BR-001',
    item_description: 'Brake shoe',
    bin_location: 'A1',
    unit: 'PCS',
    system_qty: 4000,
    counted_qty: null,
    unit_cost: null,
    counted_by: null,
    counted_at: null,
    note: null,
    approved: false,
    last_cost: 25000,
    ...over,
  };
}

function backendDetail(over: Partial<BDetail> = {}): BDetail {
  return { count: backendCountHeader(), lines: [backendCountLine()], ...over };
}

type BAdj = BackendResponse<'stock_adjustment_get'>;

function backendAdjustment(over: Partial<BAdj> = {}): BAdj {
  return {
    id: 9,
    number: null,
    reason: 'DAMAGED',
    status: 'DRAFT',
    business_date: '2026-12-16',
    note: null,
    lines: [
      {
        id: 91,
        line_no: 1,
        item_id: 7,
        item_code: 'BR-001',
        item_description: 'Brake shoe',
        unit: 'PCS',
        qty: -2000,
        unit_cost: null,
        last_cost: 25000,
        note: null,
        stock_movement_id: null,
      },
    ],
    posted_at: null,
    row_version: 1,
    ...over,
  };
}

describe('stock counts (F05-FR-020..026)', () => {
  it('a count is created with the scope names resolved to ids, the mode and the business date', async () => {
    const backend = new FakeBackend()
      .on('refdata_list', (req) => ({
        entries:
          req.kind === 'CATEGORY'
            ? [backendRef({ kind: 'CATEGORY', id: 3, name: 'Brakes' })]
            : [backendRef({ kind: 'MAKE', id: 4, name: 'Bajaj' })],
      }))
      .on('stock_count_create', () => backendDetail());

    const count = await bridge(backend).call<unknown, StockCount>('stock_count_create', {
      client_request_id: 'draft-1',
      mode: 'NORMAL',
      scope: { category: 'Brakes', make: 'Bajaj', bin_from: ' A1 ', bin_to: '' },
      business_date: '2026-12-16',
      note: '  Monthly  ',
    });

    expect(backend.requestsFor('stock_count_create')).toEqual([
      {
        client_request_id: 'draft-1',
        mode: 'NORMAL',
        scope: { category_id: 3, make_id: 4, bin_from: 'A1', item_ids: [] },
        business_date: '2026-12-16',
        note: 'Monthly',
      },
    ]);
    expect(count).toMatchObject({ id: 5, mode: 'NORMAL', status: 'COUNTING', number: null });
    expect(count.lines).toEqual([
      expect.objectContaining({
        item_id: 7,
        code: 'BR-001',
        bin: 'A1',
        system_qty: 4000,
        counted_qty: null,
        unit_cost: null,
        last_cost: 25000,
        approved: false,
      }),
    ]);
  });

  it('a scope name that is not in the list is refused before any count is made', async () => {
    const backend = new FakeBackend().on('refdata_list', () => ({ entries: [] }));

    const err = await bridge(backend)
      .call('stock_count_create', {
        client_request_id: 'draft-2',
        mode: 'NORMAL',
        scope: { category: 'Nothing' },
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'category' } });
    expect(backend.count('stock_count_create')).toBe(0);
  });

  it('an opening count is created with no scope filter (the whole shop, counted from zero)', async () => {
    const backend = new FakeBackend().on('stock_count_create', () =>
      backendDetail({
        count: backendCountHeader({ mode: 'OPENING', scope: { item_ids: [] } }),
        lines: [],
      }),
    );

    const count = await bridge(backend).call<unknown, StockCount>('stock_count_create', {
      client_request_id: 'open-1',
      mode: 'OPENING',
      scope: {},
      business_date: '2026-12-01',
    });

    expect(backend.requestsFor('stock_count_create')).toEqual([
      {
        client_request_id: 'open-1',
        mode: 'OPENING',
        scope: { item_ids: [] },
        business_date: '2026-12-01',
      },
    ]);
    expect(count).toMatchObject({ mode: 'OPENING', lines: [] });
  });

  it('lines are added with the counted total, a unit cost and an approval token only when given', async () => {
    const backend = new FakeBackend().on('stock_count_add_lines', () =>
      backendDetail({ lines: [backendCountLine({ counted_qty: 3000, unit_cost: 26000 })] }),
    );

    const count = await bridge(backend).call<unknown, StockCount>('stock_count_add_lines', {
      count_id: 5,
      lines: [
        {
          item_id: 7,
          counted_qty: 3000,
          unit_cost: 26000,
          note: ' shelf ',
          approval_token: 'tok-a',
        },
        { item_id: 8, counted_qty: 0 },
      ],
    });

    expect(backend.requestsFor('stock_count_add_lines')).toEqual([
      {
        count_id: 5,
        lines: [
          {
            item_id: 7,
            counted_qty: 3000,
            unit_cost: 26000,
            note: 'shelf',
            approval_token: 'tok-a',
          },
          { item_id: 8, counted_qty: 0 },
        ],
      },
    ]);
    expect(count.lines[0]).toMatchObject({ counted_qty: 3000, unit_cost: 26000 });
  });

  it('a scan adds the quantity to the item named by the barcode, and returns the count', async () => {
    const backend = new FakeBackend().on('stock_count_scan', () =>
      backendDetail({ lines: [backendCountLine({ counted_qty: 1000 })] }),
    );

    const count = await bridge(backend).call<unknown, StockCount>('stock_count_scan', {
      count_id: 5,
      barcode: ' 4790001 ',
    });

    expect(backend.requestsFor('stock_count_scan')).toEqual([{ count_id: 5, barcode: '4790001' }]);
    expect(count.lines[0]?.counted_qty).toBe(1000);
  });

  it('get returns the whole count; the variance maps every row and the gain and loss values', async () => {
    const variance: StockCountVariance = {
      count_id: 5,
      rows: [],
      uncounted: 0,
      gain_value: null,
      loss_value: null,
    };
    const backend = new FakeBackend()
      .on('stock_count_get', () => backendDetail())
      .on('stock_count_variance', () => ({
        count_id: 5,
        rows: [
          {
            item_id: 7,
            item_code: 'BR-001',
            item_description: 'Brake shoe',
            system_qty: 4000,
            counted_qty: 3000,
            difference: -1000,
            value: -25000,
          },
          {
            item_id: 8,
            item_code: 'BR-002',
            item_description: 'Brake cable',
            system_qty: 0,
            counted_qty: null,
            difference: null,
            value: null,
          },
        ],
        uncounted: 1,
        gain_value: 0,
        loss_value: 25000,
      }));

    const got = await bridge(backend).call<unknown, StockCount>('stock_count_get', { count_id: 5 });
    const v = await bridge(backend).call<unknown, StockCountVariance>('stock_count_variance', {
      count_id: 5,
    });

    expect(got.id).toBe(5);
    expect(backend.requestsFor('stock_count_variance')).toEqual([{ count_id: 5 }]);
    expect(v.rows).toEqual([
      {
        item_id: 7,
        code: 'BR-001',
        description: 'Brake shoe',
        system_qty: 4000,
        counted_qty: 3000,
        difference: -1000,
        value: -25000,
      },
      {
        item_id: 8,
        code: 'BR-002',
        description: 'Brake cable',
        system_qty: 0,
        counted_qty: null,
        difference: null,
        value: null,
      },
    ]);
    expect(v).toMatchObject({ uncounted: 1, gain_value: 0, loss_value: 25000 });
    expect(variance.rows).toEqual([]);
  });

  it('a post sends the uncounted rule with no warnings to acknowledge, then reads the whole count back', async () => {
    const posted: BackendResponse<'stock_count_post'> = {
      count: backendCountHeader({
        status: 'POSTED',
        number: 'CNT-000001',
        posted_at: '2026-12-16T09:00:00Z',
      }),
      movements: 2,
      gain_value: 0,
      loss_value: 25000,
      warnings: [],
    };
    const backend = new FakeBackend()
      .on('stock_count_post', () => posted)
      .on('stock_count_get', () =>
        backendDetail({ count: backendCountHeader({ status: 'POSTED', number: 'CNT-000001' }) }),
      );

    const res = await bridge(backend).call<unknown, StockCountPostResult>('stock_count_post', {
      client_request_id: 'post-1',
      count_id: 5,
      uncounted: 'ZERO',
    });

    expect(backend.sent()).toEqual(['stock_count_post', 'stock_count_get']);
    expect(backend.requestsFor('stock_count_post')).toEqual([
      {
        client_request_id: 'post-1',
        count_id: 5,
        uncounted: 'ZERO',
        acknowledged_warnings: [],
        business_date: null,
      },
    ]);
    expect(res).toMatchObject({ movements: 2, loss_value: 25000 });
    expect(res.count).toMatchObject({ status: 'POSTED', number: 'CNT-000001' });
    expect(res.count.lines).toHaveLength(1);
  });

  it('cancel is the backend cancel for the count (nothing posted)', async () => {
    const backend = new FakeBackend().on('stock_count_cancel', () =>
      backendDetail({ count: backendCountHeader({ status: 'CANCELLED' }) }),
    );

    const count = await bridge(backend).call<unknown, StockCount>('stock_count_cancel', {
      count_id: 5,
    });

    expect(backend.requestsFor('stock_count_cancel')).toEqual([{ count_id: 5 }]);
    expect(count.status).toBe('CANCELLED');
  });
});

describe('stock adjustments (F05-FR-030/031)', () => {
  it('a draft is created with the reason, the date, the note and signed lines', async () => {
    const backend = new FakeBackend().on('stock_adjustment_create', () => backendAdjustment());

    const adj = await bridge(backend).call<unknown, StockAdjustment>('stock_adjustment_create', {
      client_request_id: 'adj-1',
      reason: 'DAMAGED',
      business_date: '2026-12-16',
      note: ' broken in transit ',
      lines: [
        { item_id: 7, qty: -2000, note: '' },
        { item_id: 8, qty: 1000, unit_cost: 9000 },
      ],
    });

    expect(backend.requestsFor('stock_adjustment_create')).toEqual([
      {
        client_request_id: 'adj-1',
        reason: 'DAMAGED',
        business_date: '2026-12-16',
        note: 'broken in transit',
        lines: [
          { item_id: 7, qty: -2000 },
          { item_id: 8, qty: 1000, unit_cost: 9000 },
        ],
      },
    ]);
    expect(adj).toMatchObject({ id: 9, status: 'DRAFT', number: null, reason: 'DAMAGED' });
    expect(adj.lines[0]).toMatchObject({ code: 'BR-001', qty: -2000, unit_cost: null });
  });

  it('an update sends the row version it last read and replaces the lines', async () => {
    const backend = new FakeBackend().on('stock_adjustment_update', () =>
      backendAdjustment({ row_version: 2, lines: [] }),
    );

    const adj = await bridge(backend).call<unknown, StockAdjustment>('stock_adjustment_update', {
      adjustment_id: 9,
      row_version: 1,
      reason: 'LOST',
      lines: [{ item_id: 7, qty: -1000 }],
    });

    expect(backend.requestsFor('stock_adjustment_update')).toEqual([
      { adjustment_id: 9, row_version: 1, reason: 'LOST', lines: [{ item_id: 7, qty: -1000 }] },
    ]);
    expect(adj.row_version).toBe(2);
  });

  it('get returns the adjustment with its lines', async () => {
    const backend = new FakeBackend().on('stock_adjustment_get', () => backendAdjustment());

    const adj = await bridge(backend).call<unknown, StockAdjustment>('stock_adjustment_get', {
      adjustment_id: 9,
    });

    expect(backend.requestsFor('stock_adjustment_get')).toEqual([{ adjustment_id: 9 }]);
    expect(adj.lines).toHaveLength(1);
  });

  it('a post that needs a warning acknowledged gets the warnings back as the error details', async () => {
    const warning = backendWarning({
      code: 'NEGATIVE_STOCK',
      key: 'NEGATIVE_STOCK:7',
      message: 'Brake shoe would go below zero.',
      details: {},
    });
    const backend = new FakeBackend().on('stock_adjustment_post', () => {
      throw backendError('VALIDATION', 'Please acknowledge the warnings', { warnings: [warning] });
    });

    const err = await bridge(backend)
      .call('stock_adjustment_post', {
        client_request_id: 'post-a',
        adjustment_id: 9,
        acknowledged_warnings: [],
      })
      .catch((e: unknown) => e);

    expect(err).toBeInstanceOf(ApiFault);
    expect(err).toMatchObject({ code: 'VALIDATION', details: { warnings: [warning] } });
  });

  it('a post with the acknowledgement and the approval token sends both; the result carries its warnings', async () => {
    const backend = new FakeBackend().on('stock_adjustment_post', () => {
      const res: BackendResponse<'stock_adjustment_post'> = {
        adjustment: backendAdjustment({
          status: 'POSTED',
          number: 'ADJ-000001',
          posted_at: '2026-12-16T10:00:00Z',
        }),
        movements: 1,
        gain_value: null,
        loss_value: 50000,
        warnings: [backendWarning({ key: 'NEGATIVE_STOCK:7' })],
      };
      return res;
    });

    const res = await bridge(backend).call<unknown, StockAdjustmentPostResult>(
      'stock_adjustment_post',
      {
        client_request_id: 'post-b',
        adjustment_id: 9,
        acknowledged_warnings: ['NEGATIVE_STOCK:7'],
        approval_token: 'tok-s',
      },
    );

    expect(backend.requestsFor('stock_adjustment_post')).toEqual([
      {
        client_request_id: 'post-b',
        adjustment_id: 9,
        acknowledged_warnings: ['NEGATIVE_STOCK:7'],
        approval_token: 'tok-s',
      },
    ]);
    expect(res.adjustment).toMatchObject({ status: 'POSTED', number: 'ADJ-000001' });
    expect(res.loss_value).toBe(50000);
    expect(res.warnings.map((w) => w.key)).toEqual(['NEGATIVE_STOCK:7']);
  });
});
