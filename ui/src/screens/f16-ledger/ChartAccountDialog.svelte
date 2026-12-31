<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { GlAccount } from '../../lib/api/generated/GlAccount';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import { flag, text, type FormField, type FormSubmit } from '../../lib/components/form';
  import { t } from '../../lib/i18n';
  import { ACCOUNT_TYPES, SUB_TYPES } from './chart';

  interface Props {
    /** The account to edit; absent for a new one. */
    account?: GlAccount;
    onclose: () => void;
    onsaved: () => void;
  }
  let { account, onclose, onsaved }: Props = $props();
  const editing = untrack(() => account);
  // F16-FR-001: an account with postings, and one the system posts to, keeps its code and type.
  const fixed =
    !!editing && (editing.has_postings || editing.is_control || editing.is_cash || editing.is_bank);

  const fields: FormField[] = [
    {
      name: 'code',
      label: t('ledger.chart.code'),
      type: 'text',
      required: true,
      disabled: fixed,
      hint: fixed ? t('ledger.chart.fixed') : t('ledger.chart.codeHint'),
    },
    { name: 'name', label: t('ledger.chart.name'), type: 'text', required: true },
    {
      name: 'type',
      label: t('ledger.chart.type'),
      type: 'select',
      disabled: fixed,
      options: ACCOUNT_TYPES.map((x) => ({ value: x, label: t(`ledger.chart.type.${x}`) })),
    },
    // One list per type, so the sub-type always belongs to the chosen type.
    ...ACCOUNT_TYPES.map((x): FormField => ({
      name: `sub_${x}`,
      label: t('ledger.chart.subType'),
      type: 'select',
      disabled: fixed,
      options: SUB_TYPES[x].map((s) => ({ value: s, label: t(`ledger.chart.sub.${s}`) })),
      when: (v) => v.type === x,
    })),
    {
      name: 'allow_manual',
      label: t('ledger.chart.manualLabel'),
      type: 'check',
      wide: true,
      disabled: editing?.is_control,
    },
    ...(editing
      ? [
          {
            name: 'is_active',
            label: t('ledger.accounts.active'),
            type: 'check',
          } satisfies FormField,
        ]
      : []),
  ];

  const initial = {
    code: editing?.code ?? '',
    name: editing?.name ?? '',
    type: editing?.type ?? 'EXPENSE',
    ...Object.fromEntries(
      ACCOUNT_TYPES.map((x) => [
        `sub_${x}`,
        editing?.type === x ? editing.sub_type : SUB_TYPES[x][0],
      ]),
    ),
    allow_manual: editing?.allow_manual ?? true,
    is_active: editing?.is_active ?? true,
  };

  async function submit({ values, requestId }: FormSubmit): Promise<void> {
    const type = text(values, 'type');
    const shape = { code: text(values, 'code'), type, sub_type: text(values, `sub_${type}`) };
    if (editing) {
      await api.direct('gl_accounts_update', {
        id: editing.id,
        name: text(values, 'name'),
        ...(fixed ? {} : shape),
        ...(editing.is_control ? {} : { allow_manual: flag(values, 'allow_manual') }),
        is_active: flag(values, 'is_active'),
        row_version: editing.row_version,
      });
    } else {
      await api.direct('gl_accounts_create', {
        client_request_id: requestId,
        name: text(values, 'name'),
        ...shape,
        allow_manual: flag(values, 'allow_manual'),
      });
    }
    onsaved();
  }
</script>

<FormDialog
  title={editing ? t('ledger.chart.editTitle') : t('ledger.chart.new')}
  width={600}
  {fields}
  {initial}
  onsubmit={submit}
  {onclose}
/>
