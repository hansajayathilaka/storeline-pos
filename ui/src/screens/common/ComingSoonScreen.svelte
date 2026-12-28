<script lang="ts">
  import Hourglass from '@lucide/svelte/icons/hourglass';
  import { t } from '../../lib/i18n';
  import { describeScreen } from '../../lib/shell/menu';
  import type { ScreenProps } from '../../lib/shell/registry';

  let { tab }: ScreenProps = $props();
  const info = $derived(describeScreen(tab.screen));
</script>

<section class="soon">
  <div class="icon"><Hourglass size={28} /></div>
  <h1>{tab.title}</h1>
  <p class="lead">{info.slice >= 6 ? t('soon.p1') : t('soon.slice', { slice: info.slice })}</p>
  <p class="muted">{t('soon.body')}</p>
  <p class="muted"><kbd>Esc</kbd> {t('soon.close')} · <kbd>Ctrl+K</kbd> {t('soon.palette')}</p>
</section>

<style>
  .soon {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-2);
    min-height: 100%;
    padding: var(--sp-8);
    text-align: center;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    margin-bottom: var(--sp-2);
    border: 1px dashed var(--border-strong);
    border-radius: 50%;
    color: var(--text-muted);
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .lead {
    font-weight: 600;
    color: var(--primary);
  }
  p {
    max-width: 460px;
  }
</style>
