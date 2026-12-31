<script lang="ts">
  // F01-FR-010: the Owner forgot the password. The recovery code from first run sets a new one, and a
  // new code replaces the used one.
  import { api } from '../../lib/api/client';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import { text, type FormSubmit } from '../../lib/components/form';
  import { t } from '../../lib/i18n';

  interface Props {
    userCode: string;
    onclose: () => void;
    /** The new one-time recovery code, to show before anything else. */
    onrecovered: (recoveryCode: string) => void;
  }
  let { userCode, onclose, onrecovered }: Props = $props();

  async function submit({ values }: FormSubmit): Promise<void> {
    const res = await api.direct('auth_recover_owner', {
      user_code: text(values, 'user_code'),
      recovery_code: text(values, 'recovery_code'),
      new_password: String(values.new_password),
    });
    onrecovered(res.recovery_code);
  }
</script>

<FormDialog
  title={t('recover.title')}
  intro={t('recover.intro')}
  width={520}
  fields={[
    {
      name: 'user_code',
      label: t('login.userCode'),
      type: 'text',
      required: true,
      upper: true,
      wide: true,
    },
    { name: 'recovery_code', label: t('recover.code'), type: 'text', required: true, wide: true },
    {
      name: 'new_password',
      label: t('recover.newPassword'),
      type: 'password',
      required: true,
      wide: true,
      hint: t('setup.passwordHint'),
    },
  ]}
  initial={{ user_code: userCode }}
  submitLabel={t('recover.submit')}
  onsubmit={submit}
  {onclose}
/>
