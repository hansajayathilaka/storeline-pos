<script lang="ts">
  // F22 master-data import (owner only): choose spreadsheets (CSV) or a JSON package, check, then
  // import. CSV files are turned into a package here first; problems in them are listed with file, row
  // and column and nothing is sent. Nothing is written by the check; the import is one transaction on
  // the server, of exactly the text that was checked.
  import { tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { ScreenProps } from '../../lib/shell/registry';
  import type { FieldError } from '../../lib/api/types';
  import type { MastersImportApplyResponse } from '../../lib/api/generated/MastersImportApplyResponse';
  import type { MastersImportPreviewResponse } from '../../lib/api/generated/MastersImportPreviewResponse';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { t } from '../../lib/i18n';
  import { RequestIds } from '../../lib/util/requestId';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { ui } from '../../lib/shell/ui.svelte';
  import { CsvSyntaxError, type CsvTable, parseCsv } from './csv';
  import {
    CSV_KINDS,
    type CsvKind,
    detectKind,
    headingScore,
    requiredHeadings,
    templateCsv,
  } from './csv.columns';
  import { type CsvError, type CsvSource, convertCsv } from './csv.convert';
  import { mastersKeys } from './masters.keys';
  import {
    ENTITY_KEYS,
    PACKAGE_ACCEPT,
    PackageFileError,
    isCsvName,
    newRequestId,
    overwrittenRecords,
    readCsvFile,
    readPackageFile,
    saveTextFile,
    totals,
  } from './masters.logic';

  /** A chosen spreadsheet; the kind is null until the headings or the user say it. */
  interface CsvChoice {
    name: string;
    table: CsvTable;
    kind: CsvKind | null;
  }
  /** What is sent to the backend. */
  interface Payload {
    name: string;
    content: string;
  }

  let { tab: _tab }: ScreenProps = $props();

  const canImport = $derived(session.can('masters.import'));

  // Raw state: the texts can be many MB and are only ever replaced as a whole.
  let packageFile = $state.raw<Payload | null>(null);
  let csvFiles = $state.raw<CsvChoice[]>([]);
  let csvErrors = $state.raw<CsvError[]>([]);
  /** The package that was checked; the import sends this same text. */
  let payload = $state.raw<Payload | null>(null);
  let fileError = $state<string | null>(null);
  let preview = $state<MastersImportPreviewResponse | null>(null);
  let result = $state<MastersImportApplyResponse | null>(null);
  let error = $state<{ message: string; errors: FieldError[] } | null>(null);
  let phase = $state<'idle' | 'checking' | 'importing'>('idle');
  let inputEl: HTMLInputElement | undefined = $state();
  let outcomeEl: HTMLElement | undefined = $state();
  /** Counts the choices, so that a slow read of an earlier choice is dropped. */
  let choice = 0;

  const checked = $derived(preview !== null && preview.can_apply && preview.errors.length === 0);
  const kindMissing = $derived(csvFiles.some((f) => f.kind === null));
  const chosen = $derived(packageFile !== null || (csvFiles.length > 0 && !kindMissing));
  const canCheck = $derived(canImport && chosen && phase === 'idle');
  const canApply = $derived(
    canImport && checked && payload !== null && phase === 'idle' && result === null,
  );
  const overwritten = $derived(
    csvFiles.length > 0 && preview && !result ? overwrittenRecords(preview.counts) : 0,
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

  function kindLabel(kind: CsvKind): string {
    return entityLabel(kind);
  }

  function csvErrorText(e: CsvError): string {
    return t(`masters.csv.error.${e.code}`, e.params);
  }

  function syntaxText(name: string, e: CsvSyntaxError): string {
    return t(`masters.csv.syntax.${e.code}`, { file: name, row: e.row ?? 1 });
  }

  /** Forget what the previous check produced; the files stay chosen. */
  function clearOutcome(): void {
    payload = null;
    csvErrors = [];
    preview = null;
    result = null;
    error = null;
  }

  /** Without this the browser reports no change when a corrected file is chosen again by the same name. */
  function forgetInput(): void {
    if (inputEl) inputEl.value = '';
  }

  /** New files clear everything the previous ones produced. */
  async function chooseFiles(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const files = [...(input.files ?? [])];
    const mine = ++choice;
    packageFile = null;
    csvFiles = [];
    fileError = null;
    clearOutcome();
    const [first] = files;
    if (!first) return;

    const allCsv = files.every((f) => isCsvName(f.name));
    if (files.length > 1 && !allCsv) {
      fileError = t('masters.error.mixed');
      return;
    }
    if (!allCsv) {
      try {
        const read = await readPackageFile(first);
        if (mine === choice) packageFile = { name: read.name, content: read.content };
      } catch (e) {
        if (mine === choice) fileError = fileErrorText(e);
      }
      return;
    }

    const read: CsvChoice[] = [];
    for (const f of files) {
      try {
        const table = parseCsv((await readCsvFile(f)).content, headingScore);
        read.push({ name: f.name, table, kind: detectKind(table.records[0] ?? []) });
      } catch (e) {
        if (mine === choice) {
          fileError =
            e instanceof CsvSyntaxError ? syntaxText(f.name, e) : `${f.name}: ${fileErrorText(e)}`;
        }
        return;
      }
      if (mine !== choice) return;
    }
    csvFiles = read;
  }

  function setKind(index: number, value: string): void {
    const kind = CSV_KINDS.find((k) => k === value) ?? null;
    csvFiles = csvFiles.map((f, i) => (i === index ? { ...f, kind } : f));
    clearOutcome();
  }

  /** The package of the chosen spreadsheets, or null when they have problems (now listed). */
  async function convertChosen(): Promise<Payload | null> {
    const sources: CsvSource[] = csvFiles.flatMap(({ name, table, kind }) =>
      kind ? [{ name, table, kind }] : [],
    );
    // The import overwrites the shop name, units and categories it is given: send back the shop's own.
    const [company, units, categories, makes] = await Promise.all([
      api.admin.company(),
      api.refdata.entries({ kind: 'UNIT' }),
      api.refdata.entries({ kind: 'CATEGORY' }),
      api.refdata.entries({ kind: 'MAKE' }),
    ]);
    const converted = convertCsv(sources, { company, units, categories, makes });
    if (!converted.ok) {
      csvErrors = converted.errors;
      return null;
    }
    return { name: sources.map((s) => s.name).join(' + '), content: converted.content };
  }

  async function check(): Promise<void> {
    if (!canCheck) return;
    phase = 'checking';
    clearOutcome();
    try {
      const next = packageFile ?? (await convertChosen());
      if (next) {
        preview = await api.masters.preview({ content: next.content, file_name: next.name });
        payload = next;
      }
    } catch (e) {
      preview = null;
      error = errorOf(e);
    } finally {
      phase = 'idle';
    }
    await showOutcome();
  }

  const ids = new RequestIds(newRequestId);

  async function importNow(): Promise<void> {
    if (!canApply) return;
    if (overwritten > 0) {
      const yes = await ui.confirm(
        t('masters.csv.overwriteTitle'),
        t('masters.csv.overwrite', { count: overwritten }),
        false,
      );
      if (!yes) return;
    }
    const sending = payload;
    if (!sending || !canApply) return;
    phase = 'importing';
    error = null;
    try {
      const body = { content: sending.content, file_name: sending.name };
      result = await ids.send('apply', body, (id) =>
        api.masters.apply({ ...body, client_request_id: id }),
      );
      toasts.show(t('masters.done'), 'success');
    } catch (e) {
      error = errorOf(e);
    } finally {
      phase = 'idle';
    }
    await showOutcome();
  }

  /** The button that was pressed was disabled while busy and lost the focus: continue at the result. */
  async function showOutcome(): Promise<void> {
    await tick();
    outcomeEl?.focus();
  }

  function saveTemplate(kind: CsvKind): void {
    const file = templateCsv(kind);
    saveTextFile(file.name, file.content, 'text/csv;charset=utf-8');
    toasts.show(t('masters.csv.templateSaved', { name: file.name }), 'success');
  }

  $effect(() =>
    untrack(() =>
      keys.mount(
        'screen',
        mastersKeys({
          choose: () => inputEl?.click(),
          check: () => void check(),
          importNow: () => void importNow(),
        }),
      ),
    ),
  );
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
    <label for="masters-file">{t('masters.fileLabel')} <kbd>Alt+O</kbd></label>
    <input
      bind:this={inputEl}
      id="masters-file"
      type="file"
      multiple
      accept={PACKAGE_ACCEPT}
      disabled={!canImport || busy}
      onclick={forgetInput}
      onchange={chooseFiles}
    />
    {#if packageFile}
      <span class="file-name">{t('masters.fileChosen', { name: packageFile.name })}</span>
    {/if}
    {#if csvFiles.length > 0}
      <ul class="files">
        {#each csvFiles as f, i (i)}
          <li>
            <label for="masters-kind-{i}" class="file-name">{f.name}</label>
            <select
              id="masters-kind-{i}"
              class="input kind"
              value={f.kind ?? ''}
              disabled={busy}
              onchange={(e) => setKind(i, e.currentTarget.value)}
            >
              <option value="" disabled>{t('masters.csv.chooseKind')}</option>
              {#each CSV_KINDS as kind (kind)}
                <option value={kind}>{kindLabel(kind)}</option>
              {/each}
            </select>
          </li>
        {/each}
      </ul>
      {#if kindMissing}
        <p class="notice" role="status">{t('masters.csv.kindMissing')}</p>
      {/if}
    {/if}
    <div class="actions">
      <button type="button" class="btn btn-primary" disabled={!canCheck} onclick={check}>
        {phase === 'checking' ? t('masters.checking') : t('masters.check')}
      </button>
      <button type="button" class="btn btn-primary" disabled={!canApply} onclick={importNow}>
        {phase === 'importing' ? t('masters.importing') : t('masters.import')}
      </button>
    </div>
  </form>

  <section class="templates" aria-labelledby="masters-templates">
    <h2 id="masters-templates">{t('masters.csv.templatesTitle')}</h2>
    <p class="help">{t('masters.csv.help')}</p>
    <p class="help">{t('masters.csv.noBalances')}</p>
    <ul>
      {#each CSV_KINDS as kind (kind)}
        <li>
          <button type="button" class="btn" onclick={() => saveTemplate(kind)}>
            {t('masters.csv.template', { kind: kindLabel(kind) })}
          </button>
          <span class="help">
            {t('masters.csv.required', { columns: requiredHeadings(kind).join(', ') })}
          </span>
        </li>
      {/each}
    </ul>
  </section>

  {#if busy}
    <p class="status" role="status" aria-live="polite">
      {phase === 'importing' ? t('masters.importingNote') : t('masters.checkingNote')}
    </p>
  {/if}

  <ErrorPanel message={fileError ?? undefined} />

  <div class="outcome" bind:this={outcomeEl} tabindex="-1">
    <ErrorPanel message={error?.message} errors={error?.errors ?? []} />

    {#if csvErrors.length > 0}
      <section class="csv-errors" role="alert" aria-labelledby="masters-csv-errors">
        <h2 id="masters-csv-errors">
          {t('masters.csv.errorsTitle', { count: csvErrors.length })}
        </h2>
        <p class="help">{t('masters.csv.errorsHelp')}</p>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div class="scroll" tabindex="0" role="group" aria-labelledby="masters-csv-errors">
          <table class="counts">
            <thead>
              <tr>
                <th scope="col">{t('masters.csv.col.file')}</th>
                <th scope="col" class="num">{t('masters.csv.col.row')}</th>
                <th scope="col">{t('masters.csv.col.column')}</th>
                <th scope="col">{t('masters.csv.col.problem')}</th>
              </tr>
            </thead>
            <tbody>
              {#each csvErrors.slice(0, ISSUE_LIMIT) as e, i (i)}
                <tr>
                  <td>{e.file}</td>
                  <td class="num">{e.row ?? ''}</td>
                  <td>{e.column ?? ''}</td>
                  <td>{csvErrorText(e)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        {#if csvErrors.length > ISSUE_LIMIT}
          <p class="help">{t('masters.issuesMore', { count: csvErrors.length - ISSUE_LIMIT })}</p>
        {/if}
      </section>
    {/if}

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

    {#if overwritten > 0}
      <p class="notice" role="note">{t('masters.csv.overwrite', { count: overwritten })}</p>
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
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <ul class="scroll" tabindex="0">
          {#each issues.slice(0, ISSUE_LIMIT) as line, i (i)}
            <li>{line}</li>
          {/each}
        </ul>
        {#if issues.length > ISSUE_LIMIT}
          <p class="help">{t('masters.issuesMore', { count: issues.length - ISSUE_LIMIT })}</p>
        {/if}
      </section>
    {/if}
  </div>
</section>

<style>
  .masters {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    height: 100%;
    padding: var(--sp-4);
    overflow: auto;
  }
  .masters > * {
    flex-shrink: 0;
    max-width: 64rem;
  }
  h1 {
    margin: 0;
    font-size: calc(20px * var(--fs-scale));
  }
  h2 {
    margin: 0;
    font-size: calc(16px * var(--fs-scale));
  }
  .help {
    margin: var(--sp-1) 0 0;
    color: var(--text-muted);
  }
  .notice {
    margin: 0;
    padding: var(--sp-2);
    border: 1px solid var(--warning);
    border-left-width: 4px;
    border-radius: var(--radius);
  }
  .pick,
  .outcome {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .pick {
    align-items: flex-start;
  }
  .files,
  .templates ul {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: var(--sp-1) 0 0;
    padding: 0;
    list-style: none;
  }
  .files li,
  .templates li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .kind {
    width: auto;
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
  }
  .file-name {
    font-family: var(--font-mono);
  }
  .counts {
    width: 100%;
    border-collapse: collapse;
  }
  .counts caption {
    padding: var(--sp-1) 0;
    font-weight: 600;
    text-align: left;
  }
  .counts th,
  .counts td {
    padding: var(--sp-1) var(--sp-2);
    border-bottom: 1px solid var(--border);
    text-align: left;
  }
  .counts .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .csv-errors h2 {
    color: var(--danger);
  }
  .scroll {
    max-height: 18rem;
    margin: var(--sp-1) 0 0;
    overflow: auto;
  }
  .issues ul {
    padding-left: var(--sp-5);
  }
</style>
