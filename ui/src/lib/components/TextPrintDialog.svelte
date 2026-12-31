<script lang="ts">
  // The text of a printed document (`DocumentTextResponse`): read it here, or send it to the printer
  // that is set up for the document type (F19-FR-010).
  import { api } from '../api/client';
  import { isApiError } from '../api/transport';
  import type { PrintDocumentRequest } from '../api/generated/PrintDocumentRequest';
  import { t } from '../i18n';
  import { toasts } from '../shell/toasts.svelte';
  import { newRequestId } from '../util/requestId';
  import ErrorPanel from './ErrorPanel.svelte';
  import Modal from './Modal.svelte';

  interface Props {
    title: string;
    content: string;
    docType: PrintDocumentRequest['doc_type'];
    docId: number;
    onclose: () => void;
  }
  let { title, content, docType, docId, onclose }: Props = $props();

  // One id for the print this dialog is for: F8 again after a lost answer cannot print it twice.
  const requestId = newRequestId();
  let busy = $state(false);
  let error = $state('');

  async function print(): Promise<void> {
    if (busy) return;
    busy = true;
    error = '';
    try {
      await api.direct('print_document', {
        client_request_id: requestId,
        doc_type: docType,
        doc_id: docId,
      });
      toasts.show(t('print.sent', { doc: title }), 'success');
      onclose();
    } catch (e) {
      error = isApiError(e) ? e.message : t('form.failed');
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  label={title}
  width={780}
  onbackdrop={onclose}
  bindings={[
    { keys: 'f8', handler: () => void print(), legend: 'legend.print' },
    { keys: 'escape', handler: onclose, legend: 'legend.close' },
  ]}
>
  <div class="box">
    <h2>{title}</h2>
    <ErrorPanel message={error} />
    <pre>{content}</pre>
    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>
        {t('common.close')} <kbd>Esc</kbd>
      </button>
      <button
        class="btn btn-primary"
        type="button"
        data-autofocus
        disabled={busy}
        onclick={() => void print()}
      >
        {busy ? t('common.wait') : t('print.print')} <kbd>F8</kbd>
      </button>
    </div>
  </div>
</Modal>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    padding: 16px;
  }
  h2 {
    margin: 0;
  }
  pre {
    margin: 0;
    padding: 12px;
    overflow: auto;
    border: 1px solid var(--border-strong);
    font-size: 12px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
