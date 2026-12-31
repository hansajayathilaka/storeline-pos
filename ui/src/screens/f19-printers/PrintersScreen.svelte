<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { DocumentPrinterMap, PrinterProfile, PrintKind } from '../../lib/api/types';
  import { session } from '../../lib/session/session.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import PrinterMapDialog from './PrinterMapDialog.svelte';
  import PrinterProfileDialog from './PrinterProfileDialog.svelte';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { printerKeys } from './printers.keys';
  import { PrintersState } from './printers.state.svelte';
  import TemplateEditorDialog from './TemplateEditorDialog.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new PrintersState(untrack(() => tab.state));
  let listEl: HTMLElement | undefined = $state();

  const canEdit = $derived(session.can('settings.*'));
  let profileDialog = $state.raw<{ profile?: PrinterProfile } | null>(null);
  let mapDialog = $state.raw<{ current?: DocumentPrinterMap } | null>(null);
  let testing = $state(false);

  function saved(): void {
    profileDialog = null;
    mapDialog = null;
    toasts.show(t('printers.form.saved'), 'success');
    void vm.run();
  }

  async function test(profile: PrinterProfile): Promise<void> {
    if (testing) return;
    testing = true;
    try {
      const res = await api.direct('printer_test', { printer_profile_id: profile.id });
      toasts.show(t('printers.form.tested', { to: res.destination }), 'success');
    } catch (e) {
      toasts.show(isApiError(e) ? e.message : t('form.failed'), 'danger');
    } finally {
      testing = false;
    }
  }

  onMount(() => {
    void vm.run();
  });

  $effect(() =>
    keys.mount(
      'screen',
      printerKeys({
        move: (d) => {
          vm.setCursor(vm.cursor + d);
          void focusRow();
        },
        first: () => {
          vm.setCursor(0);
          void focusRow();
        },
        last: () => {
          vm.setCursor(vm.templates().length - 1);
          void focusRow();
        },
        run: () => void vm.run(),
        preview: () => void vm.previewTemplate(vm.current()),
        edit: () => {
          const tpl = vm.current();
          if (tpl) vm.openEditor(tpl.id);
        },
        add: () => vm.openEditor(null),
        addPrinter: () => (profileDialog = canEdit ? {} : null),
        map: () => (mapDialog = canEdit ? {} : null),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  function profileName(id: number | null): string {
    if (id === null) return '—';
    return vm.setup?.profiles.find((p) => p.id === id)?.name ?? String(id);
  }

  function logStatus(status: string): string {
    return status === 'OK' ? t('printers.log.ok') : t('printers.log.failed');
  }

  function docLabel(docType: string): string {
    return t(`printers.doc.${docType}`);
  }

  function when(iso: string): string {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
  }

  async function print(kind: PrintKind) {
    return vm.switchPreview(kind);
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('printers.title')}</h1>
      <p class="muted">{t('printers.subtitle')}</p>
    </div>
    <div class="head-actions">
      {#if canEdit}
        <button class="btn btn-primary" onclick={() => (profileDialog = {})}>
          {t('printers.form.new')} <kbd>Alt+P</kbd>
        </button>
        <button class="btn" onclick={() => (mapDialog = {})}>
          {t('printers.form.map')} <kbd>Alt+D</kbd>
        </button>
      {/if}
      <button class="btn" onclick={() => vm.openEditor(null)}>
        {t('printers.tpl.new')} <kbd>Alt+N</kbd>
      </button>
      <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
    </div>
  </header>

  <ErrorPanel message={vm.error} />

  {#if vm.setup}
    <div class="grid">
      <section class="panel">
        <h2 class="th">{t('printers.profiles')}</h2>
        <table>
          <thead>
            <tr>
              <th>{t('printers.name')}</th>
              <th>{t('printers.kind')}</th>
              <th class="num">{t('printers.columns')}</th>
              <th>{t('printers.default')}</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each vm.setup.profiles as profile (profile.id)}
              <tr>
                <td>{profile.name}</td>
                <td>{t(`printers.kind.${profile.kind}`)}</td>
                <td class="num">{profile.columns || '—'}</td>
                <td>{profile.is_default ? t('common.yes') : ''}</td>
                <td class="rowactions">
                  {#if canEdit}
                    <button class="btn" onclick={() => (profileDialog = { profile })}>
                      {t('legend.edit')}
                    </button>
                    <button class="btn" disabled={testing} onclick={() => void test(profile)}>
                      {t('printers.form.test')}
                    </button>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>

      <section class="panel">
        <h2 class="th">{t('printers.mapping')}</h2>
        <table>
          <thead>
            <tr>
              <th>{t('printers.document')}</th>
              <th>{t('printers.printer')}</th>
              <th class="num">{t('printers.copies')}</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each vm.setup.mappings as map (map.doc_type)}
              <tr>
                <td>{docLabel(map.doc_type)}</td>
                <td>{profileName(map.printer_profile_id)}</td>
                <td class="num">{map.copies}</td>
                <td class="rowactions">
                  {#if canEdit}
                    <button class="btn" onclick={() => (mapDialog = { current: map })}>
                      {t('legend.edit')}
                    </button>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>
    </div>

    <div class="grid bottom">
      <section class="panel templates">
        <h2 class="th">{t('printers.templates')}</h2>
        <div class="tplwrap" bind:this={listEl}>
          {#each vm.templates() as tpl, i (tpl.id)}
            <button
              data-row={i}
              tabindex={i === vm.cursor ? 0 : -1}
              class="tpl"
              class:cur={i === vm.cursor}
              onfocus={() => (vm.cursor = i)}
              onclick={() => void vm.previewTemplate(tpl)}
              ondblclick={() => vm.openEditor(tpl.id)}
            >
              <span class="tplname">{tpl.name}</span>
              <span class="muted mono">{docLabel(tpl.doc_type)}</span>
              <span class="muted">{t(`printers.kind.${tpl.printer_kind}`)}</span>
              <span class="muted">v{tpl.version}{tpl.is_default ? ' ✓' : ''}</span>
            </button>
          {/each}
        </div>
        <p class="muted hint">
          <kbd>F4</kbd>
          {t('printers.tpl.edit')} · <kbd>Alt+N</kbd>
          {t('printers.tpl.new')}
        </p>
      </section>

      <section class="panel log" aria-label={t('printers.log.title')}>
        <h2 class="th">{t('printers.log.title')}</h2>
        <ErrorPanel message={vm.logError} />
        {#if vm.log.length === 0 && !vm.logError}
          <p class="muted">{t('printers.log.empty')}</p>
        {:else if vm.log.length > 0}
          <table>
            <thead>
              <tr>
                <th>{t('printers.log.time')}</th>
                <th>{t('printers.log.document')}</th>
                <th class="num">{t('printers.log.copy')}</th>
                <th>{t('printers.log.printer')}</th>
                <th>{t('printers.log.status')}</th>
              </tr>
            </thead>
            <tbody>
              {#each vm.log as row (row.id)}
                <tr class:failed={row.status !== 'OK'}>
                  <td class="mono">{when(row.printed_at)}</td>
                  <td>
                    {docLabel(row.doc_type)}
                    {#if row.doc_id !== null}<span class="muted mono">#{row.doc_id}</span>{/if}
                  </td>
                  <td class="num">
                    {row.copy_no}{row.is_reprint ? ` · ${t('printers.log.reprint')}` : ''}
                  </td>
                  <td>{profileName(row.printer_profile_id)}</td>
                  <td>
                    {logStatus(row.status)}
                    {#if row.error}<span class="err" title={row.error}>{row.error}</span>{/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </section>
    </div>
  {:else}
    <p class="muted loading">{vm.loading ? t('common.loading') : t('printers.empty')}</p>
  {/if}

  <p class="muted hint">
    <kbd>↑↓</kbd>
    {t('legend.move')} · <kbd>Enter</kbd>
    {t('legend.preview')} · <kbd>F4</kbd>
    {t('printers.tpl.edit')} · <kbd>Alt+N</kbd>
    {t('printers.tpl.new')} · <kbd>F5</kbd>
    {t('legend.refresh')}
  </p>
</section>

{#if profileDialog}
  <PrinterProfileDialog
    profile={profileDialog.profile}
    onclose={() => (profileDialog = null)}
    onsaved={saved}
  />
{/if}

{#if mapDialog && vm.setup}
  <PrinterMapDialog
    profiles={vm.setup.profiles}
    current={mapDialog.current}
    onclose={() => (mapDialog = null)}
    onsaved={saved}
  />
{/if}

{#if vm.editor}
  <TemplateEditorDialog
    templates={vm.templates()}
    initialId={vm.editor.id}
    onsaved={(tpl) => void vm.templateSaved(tpl)}
    onclose={() => vm.closeEditor()}
  />
{/if}

{#if vm.preview}
  <PrintPreview
    preview={vm.preview}
    onprint={print}
    onpreview={print}
    onclose={() => vm.closePreview()}
  />
{/if}

<style>
  .rowactions {
    white-space: nowrap;
    text-align: right;
  }
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    min-height: 0;
    padding: var(--sp-4) var(--sp-5);
    overflow: auto;
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  .head-actions {
    display: flex;
    gap: var(--sp-2);
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--sp-3);
    min-height: 0;
  }
  .grid.bottom {
    flex: 1;
    min-height: 220px;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
    padding: var(--sp-3);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: auto;
  }
  .templates {
    min-height: 0;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 0 var(--sp-2);
    height: var(--row-h);
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
  }
  th {
    background: var(--surface-2);
  }
  tr.failed td {
    color: var(--danger);
  }
  .err {
    display: inline-block;
    max-width: 260px;
    margin-left: var(--sp-2);
    overflow: hidden;
    text-overflow: ellipsis;
    vertical-align: middle;
    font-size: var(--fs-xs);
  }
  .tplwrap {
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow: auto;
  }
  .tpl {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1.2fr) minmax(0, 1fr) 64px;
    gap: var(--sp-2);
    align-items: center;
    min-height: var(--row-h);
    padding: 0 var(--sp-2);
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .tpl:hover {
    background: var(--surface-2);
  }
  .tpl.cur {
    background: var(--focus-fill);
    border-color: var(--focus);
  }
  .tplname {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .loading {
    padding: var(--sp-6);
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
