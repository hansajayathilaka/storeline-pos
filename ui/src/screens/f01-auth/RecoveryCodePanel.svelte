<script lang="ts">
  import { t } from '../../lib/i18n';

  interface Props {
    /** The one-time recovery code. It is never stored in readable form, so it is shown only here. */
    code: string;
    onContinue: () => void;
  }
  let { code, onContinue }: Props = $props();

  let acknowledged = $state(false);
  let copied = $state(false);

  async function copy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(code);
      copied = true;
    } catch {
      // No clipboard in this webview: the code is on screen to write down.
      copied = false;
    }
  }

  // Closing or reloading the window before the owner continues would lose the code for good.
  function warnBeforeLeaving(e: BeforeUnloadEvent): void {
    e.preventDefault();
    e.returnValue = '';
  }
</script>

<svelte:window onbeforeunload={warnBeforeLeaving} />

<section class="recovery" aria-labelledby="recovery-title">
  <h2 id="recovery-title">{t('setup.recovery.title')}</h2>
  <p class="muted">{t('setup.recovery.intro')}</p>
  <p class="code mono" data-testid="recovery-code">{code}</p>
  <p class="warn" role="alert">{t('setup.recovery.warning')}</p>
  <div class="row">
    <button class="btn" type="button" onclick={copy}>
      {copied ? t('setup.recovery.copied') : t('setup.recovery.copy')}
    </button>
  </div>
  <label class="ack">
    <input type="checkbox" bind:checked={acknowledged} />
    <span>{t('setup.recovery.ack')}</span>
  </label>
  <button
    class="btn btn-primary continue"
    type="button"
    disabled={!acknowledged}
    onclick={onContinue}
  >
    {t('setup.recovery.continue')}
  </button>
</section>

<style>
  .recovery {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .code {
    padding: var(--sp-3);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius);
    font-size: calc(20px * var(--fs-scale));
    font-weight: 700;
    letter-spacing: 0.08em;
    text-align: center;
    user-select: all;
  }
  .warn {
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid #f5b94a;
    border-radius: var(--radius);
    color: var(--text);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .row {
    display: flex;
  }
  .ack {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--fs-small);
  }
  .continue {
    align-self: flex-start;
  }
</style>
