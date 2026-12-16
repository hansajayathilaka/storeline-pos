import type { CompanyProfile, NumberSeries, PrinterProfile } from '../../types';

/** Sample shop profile for the built-in demo data. Nothing here is copied from legacy/. */
export const COMPANY: CompanyProfile = {
  business_name: 'Buddhika Motors',
  proprietor: 'Demo Proprietor',
  address1: 'No. 1, Example Street',
  address2: 'Sample Town',
  address3: '',
  phone1: '037 555 0145',
  phone2: '071 555 0145',
  email: 'sales@buddhikamotors.example',
  registration_no: 'REG-0001',
  tax_registration_no: '',
  tagline: 'Dealers of Motorcycle & Three-Wheeler Parts',
  document_footer: 'Goods once sold cannot be returned without the invoice. Thank you!',
};

/** Invoice numbers 191–230 are used by the slice-2 seed, so the next one is 231. */
export function buildNumberSeries(): NumberSeries[] {
  const row = (doc_type: string, prefix: string, last_used: number, padding = 6): NumberSeries => ({
    doc_type,
    prefix,
    next_number: last_used + 1,
    padding,
    yearly_reset: false,
    last_used,
    updated_at: null,
  });
  return [
    row('INVOICE', 'INV-', 230),
    row('SALES_RETURN', 'SR-', 12),
    row('QUOTATION', 'QT-', 31),
    row('PROFORMA', 'PF-', 4),
    row('INSURANCE_BILL', 'INS-', 7),
    row('GRN', 'GRN-', 94),
    row('PURCHASE_RETURN', 'PR-', 5),
    row('RECEIPT', 'RC-', 118),
    row('SUPPLIER_PAYMENT', 'SP-', 52),
    row('STOCK_ADJUSTMENT', 'ADJ-', 9),
    row('STOCK_COUNT', 'CNT-', 2),
    row('COMMISSION_PAYMENT', 'CP-', 14),
    row('BANK_DEPOSIT', 'DEP-', 21),
    row('CN', 'CN-', 0),
    row('DN', 'DN-', 0),
    row('SCN', 'SCN-', 0),
    row('SDN', 'SDN-', 0),
  ];
}

export const PRINTER_PROFILES: PrinterProfile[] = [
  {
    id: 1,
    name: 'Counter dot-matrix (100 col)',
    kind: 'DOT_MATRIX',
    columns: 100,
    is_default: true,
  },
  { id: 2, name: 'Thermal 80 mm', kind: 'THERMAL', columns: 42, is_default: false },
  { id: 3, name: 'Office A4 (PDF)', kind: 'A4', columns: 0, is_default: false },
];
