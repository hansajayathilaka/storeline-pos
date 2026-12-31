<script lang="ts">
  // F01-FR-005: any user changes their own password or PIN. The current password proves who it is.
  import { api } from '../../lib/api/client';
  import { ApiFault } from '../../lib/api/transport';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import type { FormSubmit } from '../../lib/components/form';
  import { t } from '../../lib/i18n';
  import { toasts } from '../../lib/shell/toasts.svelte';

  interface Props {
    onclose: () => void;
  }
  let { onclose }: Props = $props();

  function refuse(field: string, message: string): never {
    throw new ApiFault({
      code: 'VALIDATION',
      message,
      details: { errors: [{ field, code: 'MISMATCH', message }] },
    });
  }

  async function submit({ values }: FormSubmit): Promise<void> {
    // Sent exactly as typed: sign-in does not trim a password either.
    const password = String(values.new_password);
    const pin = String(values.new_pin);
    const change = {
      ...(password !== '' ? { new_password: password } : {}),
      ...(pin !== '' ? { new_pin: pin } : {}),
    };
    if (!change.new_password && !change.new_pin) refuse('new_password', t('secret.nothing'));
    if (change.new_password && values.new_password !== values.repeat_password)
      refuse('repeat_password', t('setup.err.passwordMismatch'));
    if (change.new_pin && values.new_pin !== values.repeat_pin)
      refuse('repeat_pin', t('setup.err.pinMismatch'));
    await api.direct('auth_change_secret', {
      current_password: String(values.current_password),
      ...change,
    });
    toasts.show(t('secret.saved'), 'success');
    onclose();
  }
</script>

<FormDialog
  title={t('secret.title')}
  intro={t('secret.intro')}
  width={560}
  fields={[
    {
      name: 'current_password',
      label: t('secret.current'),
      type: 'password',
      required: true,
      wide: true,
    },
    { name: 'new_password', label: t('recover.newPassword'), type: 'password' },
    { name: 'repeat_password', label: t('setup.confirmPassword'), type: 'password' },
    { name: 'new_pin', label: t('usr.newPin'), type: 'password', maxlength: 6 },
    { name: 'repeat_pin', label: t('setup.confirmPin'), type: 'password', maxlength: 6 },
  ]}
  onsubmit={submit}
  {onclose}
/>
