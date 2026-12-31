<script lang="ts">
  // F01-FR-004: a new role starts with the permissions of an existing one; the matrix changes them.
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { Role } from '../../lib/api/types';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import { text, type FormSubmit } from '../../lib/components/form';
  import { t } from '../../lib/i18n';

  interface Props {
    roles: Role[];
    onclose: () => void;
    onsaved: (name: string) => void;
  }
  let { roles, onclose, onsaved }: Props = $props();
  // The Owner role holds everything and is not a starting point.
  const from = untrack(() => roles.filter((r) => r.code !== 'OWNER'));

  async function submit({ values, requestId }: FormSubmit): Promise<void> {
    const base = from.find((r) => r.code === values.base);
    const res = await api.direct('roles_create', {
      client_request_id: requestId,
      code: text(values, 'code'),
      name: text(values, 'name'),
      permissions: base?.permissions ?? [],
      ...(base ? { allows_pin: base.allows_pin, idle_minutes: base.idle_minutes } : {}),
    });
    onsaved(res.name);
  }
</script>

<FormDialog
  title={t('rol.new')}
  width={520}
  fields={[
    { name: 'code', label: t('usr.code'), type: 'text', required: true, upper: true },
    { name: 'name', label: t('usr.name'), type: 'text', required: true },
    {
      name: 'base',
      label: t('rol.copyFrom'),
      type: 'select',
      wide: true,
      options: [
        { value: '', label: t('rol.copyNone') },
        ...from.map((r) => ({ value: r.code, label: r.name })),
      ],
    },
  ]}
  onsubmit={submit}
  {onclose}
/>
