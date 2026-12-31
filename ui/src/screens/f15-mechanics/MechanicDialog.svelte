<script lang="ts">
  // F15-FR-001: a new mechanic, or the record of an existing one, with the commission scheme.
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { Mechanic } from '../../lib/api/types';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import {
    flag,
    optional,
    optionalId,
    text,
    type FormField,
    type FormOption,
    type FormSubmit,
  } from '../../lib/components/form';
  import { formatPct } from '../../lib/format';
  import { t } from '../../lib/i18n';

  interface Props {
    /** The mechanic to edit; absent for a new one. */
    mechanic?: Mechanic;
    /** Called with the mechanic as saved. */
    onsaved: (saved: Mechanic) => void;
    onclose: () => void;
  }
  let { mechanic, onsaved, onclose }: Props = $props();
  const editing = untrack(() => mechanic);

  const currentScheme = editing?.scheme_id ? String(editing.scheme_id) : '';

  let schemes = $state.raw<FormOption[]>([]);

  onMount(async () => {
    try {
      const res = await api.direct('commission_schemes_list', {});
      schemes = res.schemes.map((s) => ({
        value: String(s.id),
        label: s.scheme_type === 'FLAT' ? `${s.name} (${formatPct(s.default_rate_bp)})` : s.name,
      }));
    } catch {
      // Without the list the scheme stays as it is.
    }
  });

  const fields = $derived<FormField[]>([
    {
      name: 'code',
      label: t('mech.code'),
      type: 'text',
      required: true,
      upper: true,
      disabled: editing !== undefined,
      hint: editing ? undefined : t('mech.codeHint'),
    },
    { name: 'name', label: t('reflist.name'), type: 'text', required: true },
    { name: 'garage_name', label: t('mech.garage'), type: 'text' },
    { name: 'mobile', label: t('mech.mobile'), type: 'text' },
    {
      name: 'scheme_id',
      label: t('mech.scheme'),
      type: 'select',
      wide: true,
      // A scheme can be changed but not taken off (the backend keeps a missing field as it is).
      options: currentScheme
        ? schemes.some((s) => s.value === currentScheme)
          ? schemes
          : [{ value: currentScheme, label: t('mech.schemeInactive') }, ...schemes]
        : [{ value: '', label: t('mech.schemeNone') }, ...schemes],
    },
    ...(editing
      ? [{ name: 'is_active', label: t('sup.form.active'), type: 'check' } satisfies FormField]
      : []),
  ]);

  async function submit({ values, requestId }: FormSubmit): Promise<void> {
    if (editing) {
      await api.direct('mechanics_update', {
        id: editing.id,
        name: text(values, 'name'),
        garage_name: text(values, 'garage_name'),
        mobile: text(values, 'mobile'),
        // Sent only when changed: a scheme that was switched off is refused in a request.
        ...(text(values, 'scheme_id') !== currentScheme ? optionalId(values, 'scheme_id') : {}),
        is_active: flag(values, 'is_active'),
        ...(editing.row_version !== undefined ? { row_version: editing.row_version } : {}),
      });
      onsaved({
        ...editing,
        name: text(values, 'name'),
        garage_name: text(values, 'garage_name'),
        mobile: text(values, 'mobile'),
        is_active: flag(values, 'is_active'),
      });
    } else {
      const created = await api.mechanics.create({
        client_request_id: requestId,
        code: text(values, 'code'),
        name: text(values, 'name'),
        ...optional(values, 'garage_name'),
        ...optional(values, 'mobile'),
        ...optionalId(values, 'scheme_id'),
      });
      onsaved(created);
    }
  }
</script>

<FormDialog
  title={editing ? t('mech.editTitle') : t('mech.newTitle')}
  width={560}
  {fields}
  initial={editing
    ? {
        code: editing.code,
        name: editing.name,
        garage_name: editing.garage_name,
        mobile: editing.mobile,
        scheme_id: currentScheme,
        is_active: editing.is_active,
      }
    : {}}
  onsubmit={submit}
  {onclose}
/>
