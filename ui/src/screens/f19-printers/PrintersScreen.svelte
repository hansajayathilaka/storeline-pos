<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { PrintKind } from '../../lib/api/types';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import PrintPreview from '../../lib/components/PrintPreview.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { printerKeys } from './printers.keys';
  import { PrintersState } from './printers.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new PrintersState(untrack(() => tab.state));
  let listEl: HTMLElement | undefined = $state();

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
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  function profileName(id: number): string {
    return vm.setup?.profiles.find((p) => p.id === id)?.name ?? String(id);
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
    <button class="btn" onclick={() => void vm.run()}>{t('common.refresh')} <kbd>F5</kbd></button>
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
            </tr>
          </thead>
          <tbody>
            {#each vm.setup.profiles as profile (profile.id)}
              <tr>
                <td>{profile.name}</td>
                <td>{t(`printers.kind.${profile.kind}`)}</td>
                <td class="num">{profile.columns || '—'}</td>
                <td>{profile.is_default ? t('common.yes') : ''}</td>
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
            </tr>
          </thead>
          <tbody>
            {#each vm.setup.mappings as map (map.doc_type)}
              <tr>
                <td>{t(`printers.doc.${map.doc_type}`)}</td>
                <td>{profileName(map.printer_profile_id)}</td>
                <td class="num">{map.copies}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>
    </div>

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
          >
            <span class="tplname">{tpl.name}</span>
            <span class="muted mono">{tpl.doc_type}</span>
            <span class="muted">{t(`printers.kind.${tpl.printer_kind}`)}</span>
            <span class="muted">v{tpl.version}</span>
          </button>
        {/each}
      </div>
    </section>
  {:else}
    <p class="muted loading">{vm.loading ? t('common.loading') : t('printers.empty')}</p>
  {/if}

  <p class="muted hint">
    <kbd>↑↓</kbd>
    {t('legend.move')} · <kbd>Enter</kbd>
    {t('legend.preview')} · <kbd>F5</kbd>
    {t('legend.refresh')}
  </p>
</section>

{#if vm.preview}
  <PrintPreview
    preview={vm.preview}
    onprint={print}
    onpreview={print}
    onclose={() => vm.closePreview()}
  />
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    min-height: 0;
    padding: var(--sp-4) var(--sp-5);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  h1 {
    font-size: 22px;
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--sp-3);
    min-height: 0;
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
    flex: 1;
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
  .tplwrap {
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow: auto;
  }
  .tpl {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1.2fr) minmax(0, 1fr) 32px;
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
