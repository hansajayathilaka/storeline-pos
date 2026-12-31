<script lang="ts">
  // F12-FR-020: pay a supplier by cash, cheque or bank transfer. The backend settles the oldest open
  // items first; paying more than is owed needs the advance tick (F12-FR-021).
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { SupplierPaymentDetail } from '../../lib/api/generated/SupplierPaymentDetail';
  import type { SupplierPaymentMethod } from '../../lib/api/generated/SupplierPaymentMethod';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import {
    flag,
    num,
    optional,
    optionalId,
    text,
    type FormField,
    type FormOption,
    type FormSubmit,
    type FormValues,
  } from '../../lib/components/form';
  import { formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { session } from '../../lib/session/session.svelte';

  interface Props {
    supplierId: number;
    /** What the shop owes now: the amount the form starts with. */
    owed: number;
    onclose: () => void;
    onposted: (payment: SupplierPaymentDetail) => void;
  }
  let { supplierId, owed, onclose, onposted }: Props = $props();

  let cash = $state.raw<FormOption[]>([]);
  let banks = $state.raw<FormOption[]>([]);
  let ready = $state(false);
  let loadError = $state('');

  onMount(async () => {
    try {
      const [c, b] = await Promise.all([api.cashAccounts.list({}), api.bankAccounts.list({})]);
      cash = c.filter((a) => a.is_active).map((a) => ({ value: String(a.id), label: a.name }));
      banks = b.filter((a) => a.is_active).map((a) => ({ value: String(a.id), label: a.name }));
    } catch (e) {
      loadError = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      ready = true;
    }
  });

  const byBank = (v: FormValues): boolean => v.method !== 'CASH';
  const byCheque = (v: FormValues): boolean => v.method === 'CHEQUE';

  const fields = $derived<FormField[]>([
    { name: 'amount', label: t('sup.pay.amount'), type: 'money', required: true },
    {
      name: 'method',
      label: t('sup.pay.method'),
      type: 'select',
      options: [
        { value: 'CASH', label: t('sup.pay.CASH') },
        { value: 'CHEQUE', label: t('sup.pay.CHEQUE') },
        { value: 'BANK_TRANSFER', label: t('sup.pay.BANK_TRANSFER') },
      ],
    },
    {
      name: 'cash_account_id',
      label: t('sup.pay.cashAccount'),
      type: 'select',
      required: true,
      options: cash,
      when: (v) => !byBank(v),
    },
    {
      name: 'bank_account_id',
      label: t('sup.pay.bankAccount'),
      type: 'select',
      required: true,
      options: banks,
      hint: banks.length === 0 ? t('sup.pay.noBank') : undefined,
      when: byBank,
    },
    {
      name: 'cheque_no',
      label: t('sup.pay.chequeNo'),
      type: 'text',
      hint: t('sup.pay.chequeNoHint'),
      when: byCheque,
    },
    {
      name: 'cheque_date',
      label: t('sup.pay.chequeDate'),
      type: 'date',
      required: true,
      allowFuture: true,
      when: byCheque,
    },
    { name: 'business_date', label: t('sup.pay.date'), type: 'date', required: true },
    { name: 'notes', label: t('sup.form.notes'), type: 'text', wide: true, maxlength: 200 },
    { name: 'confirm_advance', label: t('sup.pay.advance'), type: 'check', wide: true },
  ]);

  const initial = $derived<FormValues>({
    amount: Math.max(0, owed),
    method: 'CASH',
    cash_account_id: cash[0]?.value ?? '',
    bank_account_id: banks[0]?.value ?? '',
    cheque_date: session.businessDate,
    business_date: session.businessDate,
  });

  async function submit({ values, requestId, acknowledged }: FormSubmit): Promise<void> {
    const res = await api.direct('supplier_payment_post', {
      client_request_id: requestId,
      supplier_id: supplierId,
      business_date: text(values, 'business_date'),
      method: text(values, 'method') as SupplierPaymentMethod,
      amount: num(values, 'amount'),
      ...(byBank(values)
        ? optionalId(values, 'bank_account_id')
        : optionalId(values, 'cash_account_id')),
      ...(byCheque(values)
        ? {
            cheque: {
              ...optional(values, 'cheque_no'),
              cheque_date: text(values, 'cheque_date'),
            },
          }
        : {}),
      allocations: [],
      auto_allocate: true,
      confirm_advance: flag(values, 'confirm_advance'),
      acknowledged_warnings: acknowledged,
      ...optional(values, 'notes'),
    });
    onposted(res.payment);
  }
</script>

{#if ready}
  <FormDialog
    title={t('sup.pay.title')}
    intro={t('sup.pay.intro', { owed: formatMoney(owed) })}
    {fields}
    {initial}
    submitLabel={t('sup.pay.post')}
    onsubmit={submit}
    {onclose}
  >
    {#snippet extra()}
      <ErrorPanel message={loadError} />
    {/snippet}
  </FormDialog>
{/if}
