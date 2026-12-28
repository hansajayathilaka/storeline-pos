<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import type { LatencyProfile } from '../api/demo';
  import { t } from '../i18n';
  import { resetDemoData } from './actions';
  import { demo } from './demo.svelte';
  import { exportFeedback } from './feedback.svelte';
  import { ui } from './ui.svelte';

  const profiles: LatencyProfile[] = ['zero', 'normal', 'slow'];
</script>

<Modal
  label={t('demo.title')}
  width={460}
  onbackdrop={() => (ui.demoPanel = false)}
  bindings={[
    {
      keys: ['escape', 'ctrl+shift+d'],
      handler: () => void (ui.demoPanel = false),
      legend: 'legend.close',
    },
    { keys: 'alt+r', handler: () => void resetDemoData(), legend: 'legend.reset' },
  ]}
>
  <div class="panel">
    <h2>{t('demo.title')}</h2>
    <p class="muted">{t('demo.intro')}</p>

    <fieldset>
      <legend class="th">{t('demo.latency')}</legend>
      {#each profiles as p (p)}
        <label>
          <input
            type="radio"
            name="latency"
            value={p}
            checked={demo.state.latency === p}
            onchange={() => demo.set({ latency: p })}
          />
          {t(`demo.latency.${p}`)}
        </label>
      {/each}
    </fieldset>

    <label class="row">
      <input
        type="checkbox"
        checked={demo.state.printerOffline}
        onchange={(e) => demo.set({ printerOffline: e.currentTarget.checked })}
      />
      {t('demo.printerOffline')}
    </label>

    <p class="muted small">{t('demo.laterNote')}</p>

    <div class="actions">
      <button class="btn" onclick={() => exportFeedback()}>{t('demo.exportFeedback')}</button>
      <button class="btn" onclick={() => void resetDemoData()}>
        {t('demo.reset')} <kbd>Alt+R</kbd>
      </button>
    </div>
    <p class="muted small">{t('demo.seedVersion', { version: demo.state.seedVersion })}</p>
  </div>
</Modal>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  fieldset {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-4);
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  label {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .small {
    font-size: var(--fs-xs);
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
    justify-content: flex-end;
  }
</style>
