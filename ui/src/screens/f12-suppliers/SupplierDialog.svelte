<script lang="ts">
  // F12-FR-001: a new supplier, or the master record of an existing one.
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { Supplier } from '../../lib/api/types';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import { flag, num, optional, text, type FormField } from '../../lib/components/form';
  import type { FormSubmit, FormValues } from '../../lib/components/form';
  import { t } from '../../lib/i18n';

  interface Props {
    /** The supplier to edit; absent for a new one. */
    supplier?: Supplier;
    onclose: () => void;
    onsaved: (saved: { id: number; code: string; name: string }) => void;
  }
  let { supplier, onclose, onsaved }: Props = $props();

  const editing = untrack(() => supplier);
  const OPTIONAL = [
    'address1',
    'address2',
    'city',
    'contact_person',
    'mobile',
    'phone',
    'email',
    'bank_name',
    'bank_account_no',
    'notes',
  ] as const;

  const fields: FormField[] = [
    {
      name: 'code',
      label: t('sup.code'),
      type: 'text',
      required: true,
      upper: true,
      disabled: editing !== undefined,
      hint: editing ? undefined : t('sup.form.codeHint'),
    },
    { name: 'name', label: t('sup.name'), type: 'text', required: true, maxlength: 80 },
    { name: 'address1', label: t('sup.form.address1'), type: 'text' },
    { name: 'address2', label: t('sup.form.address2'), type: 'text' },
    { name: 'city', label: t('sup.city'), type: 'text' },
    { name: 'contact_person', label: t('sup.form.contact'), type: 'text' },
    { name: 'mobile', label: t('sup.form.mobile'), type: 'text' },
    { name: 'phone', label: t('sup.form.phone'), type: 'text' },
    { name: 'email', label: t('sup.form.email'), type: 'text' },
    { name: 'terms_days', label: t('sup.form.terms'), type: 'int' },
    { name: 'bank_name', label: t('sup.form.bank'), type: 'text' },
    { name: 'bank_account_no', label: t('sup.form.bankAccount'), type: 'text' },
    { name: 'notes', label: t('sup.form.notes'), type: 'textarea' },
    ...(editing
      ? [
          {
            name: 'is_active',
            label: t('sup.form.active'),
            type: 'check',
            hint: t('sup.form.activeHint'),
          } satisfies FormField,
        ]
      : []),
  ];

  const initial: FormValues = editing
    ? {
        code: editing.code,
        name: editing.name,
        city: editing.city,
        mobile: editing.mobile,
        terms_days: editing.terms_days,
        address1: editing.details?.address1 ?? '',
        address2: editing.details?.address2 ?? '',
        contact_person: editing.details?.contact_person ?? '',
        phone: editing.details?.phone ?? '',
        email: editing.details?.email ?? '',
        bank_name: editing.details?.bank_name ?? '',
        bank_account_no: editing.details?.bank_account_no ?? '',
        notes: editing.details?.notes ?? '',
        is_active: editing.is_active,
      }
    : { terms_days: 30 };

  async function submit({ values, requestId, acknowledged }: FormSubmit): Promise<void> {
    if (editing) {
      // An update sends every field, so a cleared one is cleared in the record as well.
      const all = Object.fromEntries(OPTIONAL.map((k) => [k, text(values, k)]));
      const res = await api.direct('suppliers_update', {
        id: editing.id,
        name: text(values, 'name'),
        ...all,
        terms_days: num(values, 'terms_days'),
        is_active: flag(values, 'is_active'),
        ...(editing.details ? { row_version: editing.details.row_version } : {}),
        acknowledged_warnings: acknowledged,
      });
      onsaved(res.supplier);
      return;
    }
    const given = Object.assign({}, ...OPTIONAL.map((k) => optional(values, k)));
    const res = await api.direct('suppliers_create', {
      client_request_id: requestId,
      code: text(values, 'code'),
      name: text(values, 'name'),
      ...given,
      terms_days: num(values, 'terms_days'),
      acknowledged_warnings: acknowledged,
    });
    onsaved(res.supplier);
  }
</script>

<FormDialog
  title={editing ? t('sup.form.editTitle') : t('sup.form.newTitle')}
  {fields}
  {initial}
  onsubmit={submit}
  {onclose}
/>
