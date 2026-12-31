<script lang="ts">
  // F02-FR-004: a printer the shop prints on. The name must match the printer in the operating system.
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { PrinterKind } from '../../lib/api/generated/PrinterKind';
  import type { PrinterProfile } from '../../lib/api/types';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import {
    flag,
    num,
    optional,
    text,
    type FormField,
    type FormSubmit,
    type FormValues,
  } from '../../lib/components/form';
  import { t } from '../../lib/i18n';

  interface Props {
    /** The profile to edit; absent for a new one. */
    profile?: PrinterProfile;
    onclose: () => void;
    onsaved: () => void;
  }
  let { profile, onclose, onsaved }: Props = $props();
  const editing = untrack(() => profile);

  const KINDS: PrinterKind[] = ['DOT_MATRIX', 'THERMAL', 'A4', 'A5', 'PDF'];
  const columns = (list: number[]) => list.map((c) => ({ value: String(c), label: String(c) }));
  const isDot = (v: FormValues): boolean => v.kind === 'DOT_MATRIX';
  const isThermal = (v: FormValues): boolean => v.kind === 'THERMAL';

  const fields: FormField[] = [
    { name: 'name', label: t('printers.name'), type: 'text', required: true, maxlength: 60 },
    {
      name: 'kind',
      label: t('printers.kind'),
      type: 'select',
      options: KINDS.map((k) => ({ value: k, label: t(`printers.kind.${k}`) })),
    },
    {
      name: 'os_printer_name',
      label: t('printers.form.osName'),
      type: 'text',
      wide: true,
      hint: t('printers.form.osNameHint'),
      when: (v) => v.kind !== 'PDF',
    },
    {
      name: 'dot_columns',
      label: t('printers.columns'),
      type: 'select',
      options: columns([80, 100, 136]),
      when: isDot,
    },
    {
      name: 'thermal_columns',
      label: t('printers.columns'),
      type: 'select',
      options: columns([42, 48]),
      hint: t('printers.form.thermalHint'),
      when: isThermal,
    },
    {
      name: 'lines_per_page',
      label: t('printers.tpl.lines'),
      type: 'int',
      hint: t('printers.form.linesHint'),
      when: isDot,
    },
    { name: 'condensed', label: t('printers.form.condensed'), type: 'check', when: isDot },
    { name: 'cut_paper', label: t('printers.form.cut'), type: 'check', when: isThermal },
    { name: 'drawer_kick', label: t('printers.form.drawer'), type: 'check', when: isThermal },
    { name: 'is_active', label: t('sup.form.active'), type: 'check' },
  ];

  const initial: FormValues = {
    name: editing?.name ?? '',
    kind: editing?.kind ?? 'THERMAL',
    os_printer_name: editing?.details?.os_printer_name ?? '',
    dot_columns: String((editing?.kind === 'DOT_MATRIX' && editing.columns) || 80),
    thermal_columns: String((editing?.kind === 'THERMAL' && editing.columns) || 48),
    lines_per_page: editing?.details?.lines_per_page ?? 0,
    condensed: editing?.details?.condensed ?? false,
    cut_paper: editing?.details?.cut_paper ?? true,
    drawer_kick: editing?.details?.drawer_kick ?? false,
    is_active: editing?.details?.is_active ?? true,
  };

  async function submit({ values, requestId }: FormSubmit): Promise<void> {
    const dot = isDot(values);
    const thermal = isThermal(values);
    await api.direct('printer_profile_save', {
      client_request_id: requestId,
      ...(editing ? { id: editing.id } : {}),
      name: text(values, 'name'),
      kind: text(values, 'kind') as PrinterKind,
      ...optional(values, 'os_printer_name'),
      ...(dot ? { columns: num(values, 'dot_columns') } : {}),
      ...(thermal ? { columns: num(values, 'thermal_columns') } : {}),
      ...(dot && num(values, 'lines_per_page') > 0
        ? { lines_per_page: num(values, 'lines_per_page') }
        : {}),
      condensed: dot && flag(values, 'condensed'),
      cut_paper: thermal && flag(values, 'cut_paper'),
      drawer_kick: thermal && flag(values, 'drawer_kick'),
      is_active: flag(values, 'is_active'),
    });
    onsaved();
  }
</script>

<FormDialog
  title={editing ? t('printers.form.editTitle') : t('printers.form.newTitle')}
  {fields}
  {initial}
  onsubmit={submit}
  {onclose}
/>
