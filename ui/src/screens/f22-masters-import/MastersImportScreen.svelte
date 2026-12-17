<script lang="ts">
  // F22 master-data import (owner only): choose the package exported from the legacy shop, check it,
  // then import it. Nothing is written by the check; the import is one transaction on the server.
  import { api } from '../../lib/api/client';
  import type { ScreenProps } from '../../lib/shell/registry';
  import type { FieldError } from '../../lib/api/types';
  import type { MastersImportApplyResponse } from '../../lib/api/generated/MastersImportApplyResponse';
  import type { MastersImportPreviewResponse } from '../../lib/api/generated/MastersImportPreviewResponse';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { t } from '../../lib/i18n';
  import { session } from '../../lib/session/session.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import {
    ENTITY_KEYS,
    PACKAGE_ACCEPT,
    PackageFileError,
    type PackageFile,
    newRequestId,
    readPackageFile,
    totals,
  } from './masters.logic';

  let { tab: _tab }: ScreenProps = $props();

  const canImport = $derived(session.can('masters.import'));

  let file = $state<PackageFile | null>(null);
  let fileError = $state<string | null>(null);
  let preview = $state<MastersImportPreviewResponse | null>(null);
  let result = $state<MastersImportApplyResponse | null>(null);
  let error = $state<{ message: string; errors: FieldError[] } | null>(null);
  let phase = $state<'idle' | 'checking' | 'importing'>('idle');

  const checked = $derived(preview !== null && preview.can_apply && preview.errors.length === 0);
  const canCheck = $derived(canImport && file !== null && phase === 'idle');
  const canApply = $derived(
    canImport && checked && file !== null && phase === 'idle' && result === null,
  );
  const busy = $derived(phase !== 'idle');
  const sum = $derived(preview ? totals(preview.counts) : null);
  const issues = $derived(result ? result.issues : (preview?.issues ?? []));
  const ISSUE_LIMIT = 200;

  function fileErrorText(e: unknown): string {
    if (e instanceof PackageFileError) {
      if (e.code === 'WRONG_TYPE') return t('masters.error.wrongType');
      if (e.code === 'TOO_LARGE') return t('masters.error.tooLarge');
    }
    return t('masters.error.unreadable');
  }

  function errorOf(e: unknown): { message: string; errors: FieldError[] } {
    const message = e instanceof Error ? e.message : t('masters.error.failed');
    const details = (e as { details?: { errors?: FieldError[] } }).details;
    return { message, errors: Array.isArray(details?.errors) ? details.errors : [] };
  }

  function entityLabel(entity: string): string {
    const key = ENTITY_KEYS[entity];
    return key ? t(key) : entity;
  }

  /** A new file clears everything the previous file produced. */
  async function chooseFile(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const picked = input.files?.[0];
    file = null;
    preview = null;
    result = null;
    error = null;
    fileError = null;
    if (!picked) return;
    try {
      file = await readPackageFile(picked);
    } catch (e) {
      fileError = fileErrorText(e);
    }
  }

  async function check(): Promise<void> {
    if (!file || !canCheck) return;
    phase = 'checking';
    error = null;
    result = null;
    try {
      preview = await api.masters.preview({ content: file.content, file_name: file.name });
    } catch (e) {
      preview = null;
      error = errorOf(e);
    } finally {
      phase = 'idle';
    }
  }

  async function importNow(): Promise<void> {
    if (!file || !canApply) return;
    phase = 'importing';
    error = null;
    try {
      result = await api.masters.apply({
        content: file.content,
        client_request_id: newRequestId(),
        file_name: file.name,
      });
      toasts.show(t('masters.done'), 'success');
    } catch (e) {
      error = errorOf(e);
    } finally {
      phase = 'idle';
    }
  }
</script>

<section class="masters" aria-labelledby="masters-title" aria-busy={busy}>
  <header class="masters-head">
    <h1 id="masters-title">{t('masters.title')}</h1>
    <p class="help">{t('masters.help')}</p>
    <p class="help">{t('masters.scope')}</p>
  </header>

  {#if !canImport}
    <p class="notice" role="note">{t('masters.ownerOnly')}</p>
  {/if}

  <form class="pick" onsubmit={(e) => e.preventDefault()}>
    <label for="masters-file">{t('masters.fileLabel')}</label>
    <input
      id="masters-file"
      type="file"
      accept={PACKAGE_ACCEPT}
      disabled={!canImport || busy}
      onchange={chooseFile}
    />
    {#if file}
      <span class="file-name">{t('masters.fileChosen', { name: file.name })}</span>
    {/if}
    <div class="actions">
      <button type="button" class="primary" disabled={!canCheck} onclick={check}>
        {phase === 'checking' ? t('masters.checking') : t('masters.check')}
      </button>
      <button type="button" class="primary" disabled={!canApply} onclick={importNow}>
        {phase === 'importing' ? t('masters.importing') : t('masters.import')}
      </button>
    </div>
  </form>

  {#if busy}
    <p class="status" role="status" aria-live="polite">
      {phase === 'importing' ? t('masters.importingNote') : t('masters.checkingNote')}
    </p>
  {/if}

  <ErrorPanel message={fileError ?? undefined} />
  <ErrorPanel message={error?.message} errors={error?.errors ?? []} />

  {#if preview}
    {#if preview.blocked_reason}
      <ErrorPanel message={preview.blocked_reason} />
    {:else if preview.errors.length > 0}
      <ErrorPanel
        message={t('masters.packageInvalid')}
        errors={preview.errors.map((m) => ({ field: 'content', code: 'VALIDATION', message: m }))}
      />
    {:else if !result}
      <p class="summary" role="status">
        {t('masters.checkedFor', { company: preview.company_name })}
        {#if sum}
          {t('masters.checkedTotals', {
            rows: sum.file,
            insert: sum.inserted,
            update: sum.updated,
          })}
        {/if}
      </p>
    {/if}
  {/if}

  {#if preview && preview.counts.length > 0}
    <table class="counts">
      <caption>{result ? t('masters.resultTitle') : t('masters.previewTitle')}</caption>
      <thead>
        <tr>
          <th scope="col">{t('masters.col.entity')}</th>
          <th scope="col" class="num">{t('masters.col.file')}</th>
          <th scope="col" class="num">{t('masters.col.new')}</th>
          <th scope="col" class="num">{t('masters.col.changed')}</th>
          <th scope="col" class="num">{t('masters.col.same')}</th>
          <th scope="col" class="num">{t('masters.col.rejected')}</th>
        </tr>
      </thead>
      <tbody>
        {#each result ? result.counts : preview.counts as row (row.entity)}
          <tr data-entity={row.entity}>
            <th scope="row">{entityLabel(row.entity)}</th>
            <td class="num">{row.file}</td>
            <td class="num">{row.inserted}</td>
            <td class="num">{row.updated}</td>
            <td class="num">{row.unchanged}</td>
            <td class="num">{row.rejected}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}

  {#if result}
    <div class="done" role="status">
      <p>
        {t('masters.doneDetail', {
          company: result.company_name,
          source: result.source_name,
          rejected: totals(result.counts).rejected,
        })}
      </p>
      <p class="help">{t('masters.refreshed')}</p>
    </div>
  {/if}

  {#if issues.length > 0}
    <section class="issues" aria-labelledby="masters-issues">
      <h2 id="masters-issues">{t('masters.issuesTitle', { count: issues.length })}</h2>
      <ul>
        {#each issues.slice(0, ISSUE_LIMIT) as line, i (i)}
          <li>{line}</li>
        {/each}
      </ul>
      {#if issues.length > ISSUE_LIMIT}
        <p class="help">{t('masters.issuesMore', { count: issues.length - ISSUE_LIMIT })}</p>
      {/if}
    </section>
  {/if}
</section>

<style>
  .masters {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 1rem;
    max-width: 60rem;
    overflow: auto;
  }
  h1 {
    font-size: 1.25rem;
    margin: 0;
  }
  h2 {
    font-size: 1rem;
    margin: 0.5rem 0 0.25rem;
  }
  .help {
    margin: 0.25rem 0 0;
    color: var(--muted, #555);
  }
  .notice {
    padding: 0.5rem;
    border: 1px solid var(--warn, #b26a00);
  }
  .pick {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
  .actions {
    display: flex;
    gap: 0.5rem;
    width: 100%;
  }
  .file-name {
    font-family: var(--mono, monospace);
  }
  .counts {
    border-collapse: collapse;
    width: 100%;
  }
  .counts caption {
    text-align: left;
    font-weight: 600;
    padding: 0.25rem 0;
  }
  .counts th,
  .counts td {
    padding: 0.2rem 0.5rem;
    border-bottom: 1px solid var(--line, #ddd);
    text-align: left;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .issues ul {
    margin: 0;
    padding-left: 1.25rem;
    max-height: 14rem;
    overflow: auto;
  }
</style>
