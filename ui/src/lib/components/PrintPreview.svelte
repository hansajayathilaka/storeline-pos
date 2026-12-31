<script lang="ts">
  import { prototypeTools } from '../api/client';
  import type { PrintKind, PrintPreviewResult } from '../api/types';
  import { isApiError } from '../api/transport';
  import { t } from '../i18n';
  import { toasts } from '../shell/toasts.svelte';
  import Modal from './Modal.svelte';

  interface Props {
    preview: PrintPreviewResult;
    onprint: (kind: PrintKind) => Promise<PrintPreviewResult>;
    onpreview: (kind: PrintKind) => Promise<PrintPreviewResult>;
    onclose: () => void;
  }
  let { preview, onprint, onpreview, onclose }: Props = $props();
  let printed = $state<PrintPreviewResult | null>(null);
  const shown = $derived(printed ?? preview);
  let busy = $state(false);

  async function print(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      printed = await onprint(shown.kind);
      toasts.show(t('print.sent', { doc: shown.doc_no }), 'success');
    } catch (e) {
      failed(e);
    } finally {
      busy = false;
    }
  }

  async function switchTo(kind: PrintKind): Promise<void> {
    if (kind === shown.kind) return;
    try {
      printed = await onpreview(kind);
    } catch (e) {
      failed(e);
    }
  }

  /** The preview stays open, so the user can try again (F19-FR-010). */
  function failed(e: unknown): void {
    toasts.show(isApiError(e) ? e.message : t('form.failed'), 'danger');
  }
</script>

<Modal
  label={t('print.title')}
  width={780}
  onbackdrop={onclose}
  bindings={[
    { keys: 'f8', handler: () => void print(), legend: 'legend.print' },
    { keys: 'escape', handler: onclose, legend: 'legend.close' },
  ]}
>
  <div class="head">
    <h2>{t('print.title')}</h2>
    <div class="kinds">
      <button
        class="btn"
        class:sel={shown.kind === 'DOT_MATRIX'}
        onclick={() => void switchTo('DOT_MATRIX')}
      >
        {t('print.dotMatrix')}
      </button>
      <button
        class="btn"
        class:sel={shown.kind === 'THERMAL'}
        onclick={() => void switchTo('THERMAL')}
      >
        {t('print.thermal')}
      </button>
    </div>
  </div>
  <div class="paperwrap">
    <div class="paper" class:thermal={shown.kind === 'THERMAL'} class:pdf={!!shown.pdf_base64}>
      {#if prototypeTools}<div class="watermark">{t('status.prototype')}</div>{/if}
      {#if shown.copy_label}<div class="copy">{shown.copy_label}</div>{/if}
      {#if shown.pdf_base64}
        <!-- An A4 or A5 document: the PDF is shown in the viewer; the print sends the same file. -->
        <iframe
          class="pdf-frame"
          title={t('print.pdfTitle')}
          src={`data:application/pdf;base64,${shown.pdf_base64}`}
        ></iframe>
        <p class="muted pdf-note">{t('print.pdfNote')}</p>
      {:else}
        <pre aria-label={t('print.preview')}>{shown.lines.join('\n')}</pre>
      {/if}
    </div>
  </div>
  <div class="foot">
    <span class="muted">{shown.doc_no} · {shown.columns} {t('print.columns')}</span>
    <div class="actions">
      <button class="btn" onclick={onclose}>{t('common.close')} <kbd>Esc</kbd></button>
      <button class="btn btn-primary" disabled={busy} onclick={() => void print()}>
        {busy ? t('common.wait') : t('print.print')} <kbd>F8</kbd>
      </button>
    </div>
  </div>
</Modal>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    font-size: 17px;
  }
  .kinds {
    display: flex;
    gap: var(--sp-2);
  }
  .kinds .sel {
    border-color: var(--primary);
    color: var(--primary);
    font-weight: 600;
  }
  .paperwrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: var(--sp-4);
    background: var(--surface-2);
  }
  .paper.pdf {
    width: 100%;
    max-width: 100%;
    min-height: 0;
    padding: var(--sp-2);
  }
  .pdf-frame {
    display: block;
    width: 100%;
    height: 60vh;
    border: 0;
  }
  .pdf-note {
    margin: var(--sp-1) 0 0;
    font-size: var(--fs-xs);
  }
  .paper {
    position: relative;
    width: min(100%, 760px);
    margin: 0 auto;
    min-height: 340px;
    padding: var(--sp-4) var(--sp-5);
    background: var(--paper);
    color: #101418;
    border: 1px solid #d8d3c4;
    box-shadow: inset 0 0 0 1px #efeadb;
  }
  .paper.thermal {
    width: min(100%, 340px);
    padding: var(--sp-4) var(--sp-3);
  }
  pre {
    margin: 0;
    font-family: var(--font-mono);
    font-size: 11px;
    line-height: 1.35;
    white-space: pre;
    overflow-x: auto;
  }
  .thermal pre {
    font-size: 10.5px;
  }
  .watermark {
    position: absolute;
    inset: 40% 0 auto;
    transform: rotate(-18deg);
    text-align: center;
    font-size: 22px;
    font-weight: 800;
    letter-spacing: 0.12em;
    color: rgb(192 38 45 / 16%);
    pointer-events: none;
  }
  .copy {
    position: absolute;
    top: 8px;
    right: 12px;
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 700;
    color: #c0262d;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-4);
    border-top: 1px solid var(--border);
    background: var(--surface-2);
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
  }
</style>
