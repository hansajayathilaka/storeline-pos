import type { ApEntry, ApOpenItem, Supplier } from '../../types';
import { addDays } from '../../../format/date';

export interface SeededAp {
  open_items: ApOpenItem[];
  entries: ApEntry[];
}

/**
 * Opening payables (F12-FR-010): every supplier balance becomes one credit open item, so
 * Σ open_amount equals the seeded supplier balance and the ledger opens at the same figure.
 */
export function buildAp(suppliers: Supplier[], today: string): SeededAp {
  const open_items: ApOpenItem[] = [];
  const entries: ApEntry[] = [];
  let id = 0;
  for (const s of suppliers) {
    if (s.balance <= 0) continue;
    const doc_date = addDays(today, -20);
    const due_date = addDays(doc_date, s.terms_days || 30);
    const docNo = `OB-${s.code}`;
    id += 1;
    open_items.push({
      id,
      supplier_id: s.id,
      doc_type: 'OPENING',
      doc_id: null,
      doc_no: docNo,
      supplier_invoice_no: '',
      doc_date,
      due_date,
      original_amount: s.balance,
      open_amount: s.balance,
      status: 'OPEN',
      overdue_days: 0,
    });
    entries.push({
      id,
      supplier_id: s.id,
      business_date: doc_date,
      doc_type: 'OPENING',
      doc_id: null,
      doc_no: docNo,
      description: 'Opening balance',
      debit: 0,
      credit: s.balance,
      running_balance: 0,
    });
  }
  return { open_items, entries };
}
