<script lang="ts">
  // F02-FR-004: which printer a document type prints on, and how many copies.
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { DocType } from '../../lib/api/generated/DocType';
  import type { DocumentPrinterMap, PrinterProfile } from '../../lib/api/types';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import {
    num,
    optionalId,
    text,
    type FormField,
    type FormSubmit,
  } from '../../lib/components/form';
  import { t } from '../../lib/i18n';
  import { moduleOn } from '../../lib/shell/modules';

  interface Props {
    profiles: PrinterProfile[];
    /** The mapping to change; absent to choose the document first. */
    current?: DocumentPrinterMap;
    onclose: () => void;
    onsaved: () => void;
  }
  let { profiles, current, onclose, onsaved }: Props = $props();
  const start = untrack(() => current);

  const DOCS: DocType[] = [
    'INVOICE',
    'RECEIPT',
    'SALES_RETURN',
    'QUOTATION',
    'INSURANCE_BILL',
    'GRN',
    'PURCHASE_RETURN',
    'SUPPLIER_PAYMENT',
    'COMMISSION_PAYMENT',
    'BANK_DEPOSIT',
    'GL_VOUCHER',
    'GL_JOURNAL',
  ];
  /** The screens name the invoice document SALES_INVOICE; the backend calls it INVOICE. */
  const label = (d: DocType): string => t(`printers.doc.${d === 'INVOICE' ? 'SALES_INVOICE' : d}`);

  /** The documents of a module that is off are left out, unless one is being edited. */
  const offered = (d: DocType): boolean =>
    d === start?.doc_type ||
    ((d !== 'INSURANCE_BILL' || moduleOn('insurance')) &&
      (d !== 'COMMISSION_PAYMENT' || moduleOn('mechanics')));

  const fields: FormField[] = [
    {
      name: 'doc_type',
      label: t('printers.document'),
      type: 'select',
      options: DOCS.filter(offered).map((d) => ({ value: d, label: label(d) })),
    },
    { name: 'copies', label: t('printers.copies'), type: 'int', required: true },
    {
      name: 'printer_profile_id',
      label: t('printers.printer'),
      type: 'select',
      wide: true,
      options: [
        { value: '', label: t('printers.form.noPrinter') },
        ...untrack(() => profiles)
          .filter((p) => p.details?.is_active !== false)
          .map((p) => ({ value: String(p.id), label: p.name })),
      ],
    },
  ];

  async function submit({ values }: FormSubmit): Promise<void> {
    await api.direct('document_printer_map_set', {
      doc_type: text(values, 'doc_type') as DocType,
      ...optionalId(values, 'printer_profile_id'),
      copies: num(values, 'copies'),
    });
    onsaved();
  }
</script>

<FormDialog
  title={t('printers.form.mapTitle')}
  {fields}
  initial={{
    doc_type: start ? (start.doc_type === 'SALES_INVOICE' ? 'INVOICE' : start.doc_type) : 'INVOICE',
    copies: start?.copies ?? 1,
    printer_profile_id: start ? String(start.printer_profile_id) : '',
  }}
  onsubmit={submit}
  {onclose}
/>
