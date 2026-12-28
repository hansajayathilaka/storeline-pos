<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import { t } from '../i18n';
  import { ui } from './ui.svelte';
  import { tabs } from './tabs.svelte';
  import { resolveScreen } from './registry';

  const items = $derived(ui.helpItems);
  const here = $derived(items.filter((i) => i.scope !== 'global'));
  const everywhere = $derived(items.filter((i) => i.scope === 'global'));
  const screenTitle = $derived(tabs.active ? t(resolveScreen(tabs.active.screen).titleKey) : '');
</script>

<Modal
  label={t('help.title')}
  width={680}
  onbackdrop={() => (ui.help = false)}
  bindings={[
    { keys: ['escape', 'f1'], handler: () => void (ui.help = false), legend: 'legend.close' },
  ]}
>
  <div class="head">
    <h2>{t('help.title')}</h2>
    <span class="muted">{screenTitle}</span>
  </div>
  <div class="cols">
    <section>
      <h3 class="th">{t('help.thisScreen')}</h3>
      {#if here.length === 0}
        <p class="muted">{t('help.noneHere')}</p>
      {/if}
      <dl>
        {#each here as it (it.keys + it.label)}
          <dt><kbd>{it.keys}</kbd></dt>
          <dd>{t(it.label)}</dd>
        {/each}
      </dl>
    </section>
    <section>
      <h3 class="th">{t('help.everywhere')}</h3>
      <dl>
        {#each everywhere as it (it.keys + it.label)}
          <dt><kbd>{it.keys}</kbd></dt>
          <dd>{t(it.label)}</dd>
        {/each}
      </dl>
    </section>
  </div>
  <div class="foot"><kbd>Esc</kbd> {t('help.close')}</div>
</Modal>

<style>
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: var(--sp-4) var(--sp-5);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-5);
    padding: var(--sp-4) var(--sp-5);
    overflow-y: auto;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--sp-2) var(--sp-3);
    margin: var(--sp-2) 0 0;
    align-items: center;
  }
  dt {
    justify-self: end;
  }
  dd {
    margin: 0;
  }
  .foot {
    padding: var(--sp-2) var(--sp-5);
    background: var(--surface-2);
    border-top: 1px solid var(--border);
    font-size: var(--fs-xs);
    color: var(--text-muted);
  }
</style>
