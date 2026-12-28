<script lang="ts">
  import { onMount } from 'svelte';
  import type { PrintKind, PrintPreviewResult } from '../../lib/api/types';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { companyKeys } from './company.keys';
  import { CompanyState } from './company.state.svelte';

  let { tab: _tab }: ScreenProps = $props();
  const vm = new CompanyState();
  const canEdit = $derived(session.can('settings.*'));

  onMount(() => void vm.load());

  $effect(() =>
    keys.mount(
      'screen',
      companyKeys({
        save: () => void save(),
        preview: () => void preview(),
        reload: () => void vm.load(),
      }),
    ),
  );

  async function save(): Promise<void> {
    if (!canEdit) return;
    if (await vm.save()) toasts.show(t('company.saved'), 'success');
  }

  async function preview(): Promise<void> {
    await vm.previewSample();
  }

  async function doPrint(_kind: PrintKind): Promise<PrintPreviewResult> {
    if (!vm.preview) throw new Error('no preview');
    return vm.preview;
  }

  async function doPreview(kind: PrintKind): Promise<PrintPreviewResult> {
    return vm.switchPreview(kind);
  }
</script>

<section class="company">
  <header>
    <div>
      <h1>{t('company.title')}</h1>
      <p class="muted">{t('company.subtitle')}</p>
    </div>
    <div class="actions">
      <button class="btn" onclick={() => void preview()}>
        {t('company.preview')} <kbd>F8</kbd>
      </button>
      {#if canEdit}
        <button class="btn btn-primary" disabled={vm.saving} onclick={() => void save()}>
          {vm.saving ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
        </button>
      {/if}
    </div>
  </header>

  <ErrorPanel message={vm.error} />

  {#if vm.draft}
    <div class="body">
      <form class="form" onsubmit={(e) => e.preventDefault()}>
        <label class="span2">
          <span class="th">{t('company.businessName')}</span>
          <input class="input" bind:value={vm.draft.business_name} disabled={!canEdit} />
        </label>
        <label>
          <span class="th">{t('company.proprietor')}</span>
          <input class="input" bind:value={vm.draft.proprietor} disabled={!canEdit} />
        </label>
        <label>
          <span class="th">{t('company.registrationNo')}</span>
          <input class="input mono" bind:value={vm.draft.registration_no} disabled={!canEdit} />
        </label>
        <label>
          <span class="th">{t('company.address1')}</span>
          <input class="input" bind:value={vm.draft.address1} disabled={!canEdit} />
        </label>
        <label>
          <span class="th">{t('company.address2')}</span>
          <input class="input" bind:value={vm.draft.address2} disabled={!canEdit} />
        </label>
        <label>
          <span class="th">{t('company.address3')}</span>
          <input class="input" bind:value={vm.draft.address3} disabled={!canEdit} />
        </label>
        <label>
          <span class="th">{t('company.taxRegistrationNo')}</span>
          <input class="input mono" bind:value={vm.draft.tax_registration_no} disabled={!canEdit} />
        </label>
        <label>
          <span class="th">{t('company.phone1')}</span>
          <input class="input mono" bind:value={vm.draft.phone1} disabled={!canEdit} />
        </label>
        <label>
          <span class="th">{t('company.phone2')}</span>
          <input class="input mono" bind:value={vm.draft.phone2} disabled={!canEdit} />
        </label>
        <label class="span2">
          <span class="th">{t('company.email')}</span>
          <input class="input mono" bind:value={vm.draft.email} disabled={!canEdit} />
        </label>
        <label class="span2">
          <span class="th">{t('company.tagline')}</span>
          <input class="input" bind:value={vm.draft.tagline} disabled={!canEdit} />
        </label>
        <label class="span2">
          <span class="th">{t('company.footer')}</span>
          <textarea class="input textarea" rows="3" bind:value={vm.draft.document_footer}
          ></textarea>
        </label>
      </form>

      <aside class="side">
        <h2 class="th">{t('company.logo')}</h2>
        <div class="logo">{t('company.logoPlaceholder')}</div>
        <p class="muted small">{t('company.previewHint')}</p>
      </aside>
    </div>
  {:else if vm.loading}
    <p class="muted loading">{t('common.loading')}</p>
  {/if}
</section>

{#if vm.preview}
  <PrintPreview
    preview={vm.preview}
    onprint={doPrint}
    onpreview={doPreview}
    onclose={() => (vm.preview = null)}
  />
{/if}

<style>
  .company {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    height: 100%;
    min-width: 0;
    padding: var(--sp-4) var(--sp-5);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
  }
  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    gap: var(--sp-4);
    min-width: 0;
    flex: 1;
  }
  .form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-content: start;
    gap: var(--sp-2) var(--sp-3);
    min-width: 0;
    overflow-y: auto;
    padding-right: var(--sp-2);
  }
  .form label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .span2 {
    grid-column: 1 / -1;
  }
  .textarea {
    height: auto;
    padding: var(--sp-2);
    resize: vertical;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .logo {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 140px;
    padding: var(--sp-3);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--text-muted);
    text-align: center;
    font-size: var(--fs-small);
  }
  .small {
    font-size: var(--fs-xs);
  }
  .loading {
    padding: var(--sp-6);
  }
</style>
