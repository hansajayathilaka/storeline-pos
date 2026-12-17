// BridgeTransport tests for F17-FR-004: the item default tax code, and the customer and supplier
// tax status and tax number (create, update, and the supplier status command). The bridge passes the
// backend values through unchanged, and a field the screen does not set is left out of the request,
// so the backend keeps the stored value.
import { describe, expect, it } from 'vitest';
import { BridgeTransport } from './BridgeTransport';
import {
  backendCustomer,
  backendError,
  backendItem,
  backendSupplier,
  FakeBackend,
} from './testing';
import {
  customerCreateToBackend,
  customerFromBackend,
  customerUpdateToBackend,
  itemCreateToBackend,
  itemFromBackend,
  itemUpdateToBackend,
  supplierFromBackend,
} from './translate-master';
import type { CustomersCreateRequest, ItemsCreateRequest, ItemsUpdateRequest } from '../types';
import { ApiFault } from '../transport';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => 'req-party-tax-1');
}

const NEW_ITEM = {
  code: 'BRK-0101',
  description: 'Brake shoe',
  category: 'BRK',
  make: '',
  unit: 'Nos',
  is_stock: true,
  selling_price: 0,
  reorder_level: 0,
} as unknown as ItemsCreateRequest;

describe('F17-FR-004 item default tax code (translation)', () => {
  it('f17_fr_004_item_read_maps_the_default_tax_code', () => {
    expect(itemFromBackend(backendItem({ tax_code_id: 3 }), false).tax_code_id).toBe(3);
    expect(itemFromBackend(backendItem({}), false).tax_code_id).toBeNull();
  });

  it('f17_fr_004_item_create_sends_the_tax_code_only_when_chosen', () => {
    const withCode = itemCreateToBackend(
      { ...NEW_ITEM, tax_code_id: 3 },
      { categoryId: 2 },
      () => 'id-1',
    );
    expect(withCode.tax_code_id).toBe(3);
    const without = itemCreateToBackend(
      { ...NEW_ITEM, tax_code_id: null },
      { categoryId: 2 },
      () => 'id-2',
    );
    expect(without).not.toHaveProperty('tax_code_id');
  });

  it('f17_fr_004_item_update_sends_a_changed_tax_code_and_leaves_an_unset_one_out', () => {
    // Only the id and the tax code matter here; the other fields are not part of the check.
    const update = (over: Partial<ItemsUpdateRequest>) =>
      itemUpdateToBackend({ id: 5, ...over } as ItemsUpdateRequest, {});
    expect(update({ tax_code_id: 4 }).tax_code_id).toBe(4);
    expect(update({})).not.toHaveProperty('tax_code_id');
    expect(update({ tax_code_id: null })).not.toHaveProperty('tax_code_id');
  });
});

describe('F17-FR-004 customer and supplier tax status (translation)', () => {
  it('f17_fr_004_customer_read_maps_the_tax_status_and_number', () => {
    const c = customerFromBackend(backendCustomer({ tax_status: 'REGISTERED', tax_no: 'TIN-7' }));
    expect(c.tax_status).toBe('REGISTERED');
    expect(c.tax_no).toBe('TIN-7');
  });

  it('f17_fr_004_an_unknown_tax_status_reads_as_unregistered', () => {
    const c = customerFromBackend(backendCustomer({ tax_status: 'VIP' }));
    expect(c.tax_status).toBe('UNREGISTERED');
    expect(c.tax_no).toBe('');
  });

  it('f17_fr_004_customer_create_and_update_send_the_tax_fields_when_given', () => {
    const create = customerCreateToBackend(
      { name: 'Nimal', tax_status: 'REGISTERED', tax_no: 'TIN-8' } as CustomersCreateRequest,
      () => 'c-1',
    );
    expect(create.tax_status).toBe('REGISTERED');
    expect(create.tax_no).toBe('TIN-8');
    const plain = customerCreateToBackend(
      { name: 'Walk-in' } as CustomersCreateRequest,
      () => 'c-2',
    );
    expect(plain).not.toHaveProperty('tax_status');
    expect(plain).not.toHaveProperty('tax_no');

    const update = customerUpdateToBackend({
      id: 11,
      name: 'Nimal',
      tax_status: 'EXEMPT',
      tax_no: '',
    });
    expect(update.tax_status).toBe('EXEMPT');
    expect(update.tax_no).toBe('');
    expect(customerUpdateToBackend({ id: 11, name: 'Nimal' })).not.toHaveProperty('tax_status');
  });

  it('f17_fr_004_supplier_read_maps_the_tax_status_and_number', () => {
    const s = supplierFromBackend(backendSupplier({ tax_status: 'REGISTERED', tax_no: 'TIN-S1' }));
    expect(s.tax_status).toBe('REGISTERED');
    expect(s.tax_no).toBe('TIN-S1');
  });
});

describe('F17-FR-004 bridge routes for parties', () => {
  it('f17_fr_004_customer_update_passes_the_tax_status_and_returns_the_customer', async () => {
    const backend = new FakeBackend().on('customers_update', () => ({
      customer: backendCustomer({ tax_status: 'REGISTERED', tax_no: 'TIN-9' }),
      warnings: [],
    }));
    const res = await bridge(backend).call<unknown, { tax_no: string; tax_status: string }>(
      'customers_update',
      { id: 11, name: 'Nimal Fernando', tax_status: 'REGISTERED', tax_no: 'TIN-9', row_version: 2 },
    );
    expect(res.tax_status).toBe('REGISTERED');
    expect(res.tax_no).toBe('TIN-9');
    expect(backend.calls[0]?.req).toMatchObject({
      id: 11,
      tax_status: 'REGISTERED',
      tax_no: 'TIN-9',
    });
  });

  it('f17_fr_004_supplier_tax_status_set_sends_the_status_and_number', async () => {
    const backend = new FakeBackend().on('suppliers_tax_status_set', (req) =>
      backendSupplier({ tax_status: req.tax_status, tax_no: req.tax_no }),
    );
    const res = await bridge(backend).call<unknown, { tax_status: string; tax_no: string }>(
      'suppliers_tax_status_set',
      { id: 9, tax_status: 'REGISTERED', tax_no: 'TIN-S2' },
    );
    expect(res.tax_status).toBe('REGISTERED');
    expect(res.tax_no).toBe('TIN-S2');
    expect(backend.calls[0]).toEqual({
      cmd: 'suppliers_tax_status_set',
      req: { id: 9, tax_status: 'REGISTERED', tax_no: 'TIN-S2' },
    });
  });

  it('f17_fr_004_a_registered_supplier_without_a_number_is_refused_by_the_backend', async () => {
    const backend = new FakeBackend().on('suppliers_tax_status_set', () => {
      throw backendError('VALIDATION', 'A registered party needs its tax number.', {
        field: 'tax_no',
      });
    });
    const err = await bridge(backend)
      .call('suppliers_tax_status_set', { id: 9, tax_status: 'REGISTERED' })
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiFault);
    expect(err).toMatchObject({ code: 'VALIDATION' });
  });
});
