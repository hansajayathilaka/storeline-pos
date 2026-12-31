<script lang="ts">
  // One question before a posted document is reversed: why. The reason goes to the audit log.
  import { t } from '../i18n';
  import FormDialog from './FormDialog.svelte';
  import { text } from './form';

  interface Props {
    title: string;
    intro: string;
    submitLabel?: string;
    onsubmit: (reason: string, requestId: string) => Promise<void>;
    onclose: () => void;
  }
  let { title, intro, submitLabel, onsubmit, onclose }: Props = $props();
</script>

<FormDialog
  {title}
  {intro}
  width={480}
  fields={[
    {
      name: 'reason',
      label: t('form.reason'),
      type: 'text',
      required: true,
      wide: true,
      maxlength: 200,
      hint: t('form.reasonHint'),
    },
  ]}
  submitLabel={submitLabel ?? t('form.reverse')}
  onsubmit={({ values, requestId }) => onsubmit(text(values, 'reason'), requestId)}
  {onclose}
/>
