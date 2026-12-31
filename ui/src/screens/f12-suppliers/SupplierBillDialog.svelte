<script lang="ts">
  // F12-FR-010: a supplier bill with no goods (rent, repairs, transport), or the balance the shop owed
  // on the day it started with Storeline (posted to Opening balance equity).
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { SupplierBillDetail } from '../../lib/api/generated/SupplierBillDetail';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import {
    num,
    optional,
    text,
    type FormField,
    type FormOption,
    type FormSubmit,
  } from '../../lib/components/form';
  import { t } from '../../lib/i18n';
  import { session } from '../../lib/session/session.svelte';

  interface Props {
    supplierId: number;
    onclose: () => void;
    onposted: (bill: SupplierBillDetail) => void;
  }
  let { supplierId, onclose, onposted }: Props = $props();

  let accounts = $state.raw<FormOption[]>([]);
  let loadError = $state('');

  onMount(async () => {
    try {
      const res = await api.gl.accounts({});
      accounts = res.accounts
        .filter((a) => a.is_active && !a.is_control && !a.is_cash && !a.is_bank)
        .map((a) => ({ value: String(a.id), label: `${a.code} · ${a.name}` }));
    } catch (e) {
      loadError = isApiError(e) ? e.message : t('common.loadFailed');
    }
  });

  const fields = $derived<FormField[]>([
    {
      name: 'supplier_invoice_no',
      label: t('grnDoc.invoiceNo'),
      type: 'text',
      required: true,
      maxlength: 40,
    },
    { name: 'amount', label: t('note.amount'), type: 'money', required: true },
    {
      name: 'description',
      label: t('note.description'),
      type: 'text',
      required: true,
      wide: true,
      maxlength: 120,
    },
    {
      name: 'gl_account_id',
      label: t('note.account'),
      type: 'select',
      required: true,
      wide: true,
      options: [{ value: '', label: t('note.accountChoose') }, ...accounts],
      hint: t('sup.bill.accountHint'),
    },
    { name: 'business_date', label: t('sup.pay.date'), type: 'date', required: true },
    {
      name: 'due_date',
      label: t('card.dueDate'),
      type: 'date',
      allowFuture: true,
      hint: t('sup.bill.dueHint'),
    },
    { name: 'notes', label: t('sup.form.notes'), type: 'text', wide: true, maxlength: 200 },
  ]);

  async function submit({ values, requestId, acknowledged }: FormSubmit): Promise<void> {
    const res = await api.direct('supplier_bill_post', {
      client_request_id: requestId,
      supplier_id: supplierId,
      supplier_invoice_no: text(values, 'supplier_invoice_no'),
      business_date: text(values, 'business_date'),
      ...optional(values, 'due_date'),
      lines: [
        {
          description: text(values, 'description'),
          gl_account_id: num(values, 'gl_account_id'),
          amount: num(values, 'amount'),
        },
      ],
      ...optional(values, 'notes'),
      acknowledged_warnings: acknowledged,
    });
    onposted(res.bill);
  }
</script>

<FormDialog
  title={t('sup.bill.title')}
  intro={t('sup.bill.intro')}
  {fields}
  initial={{ business_date: session.businessDate }}
  submitLabel={t('sup.bill.post')}
  onsubmit={submit}
  {onclose}
>
  {#snippet extra()}
    <ErrorPanel message={loadError} />
  {/snippet}
</FormDialog>
