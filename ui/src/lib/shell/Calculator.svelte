<script lang="ts">
  import { evaluate } from '../calc/evaluate';
  import Modal from '../components/Modal.svelte';
  import { t } from '../i18n';
  import { toasts } from './toasts.svelte';
  import { ui } from './ui.svelte';

  let expr = $state('');
  let history = $state<string[]>([]);
  const result = $derived(evaluate(expr));

  function accept(): void {
    if (result.ok) {
      history = [`${expr.trim()} = ${result.value}`, ...history].slice(0, 5);
      expr = result.value;
    }
  }

  /** Ctrl+Enter: paste the result into the field that had focus before F9. */
  function paste(): void {
    if (!result.ok) return;
    const target = ui.calcReturnTo;
    ui.calculator = false;
    if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
      const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(target), 'value')?.set;
      setter?.call(target, result.value);
      target.dispatchEvent(new Event('input', { bubbles: true }));
      queueMicrotask(() => target.focus());
      toasts.show(t('calc.pasted', { value: result.value }), 'success', 1800);
    } else {
      toasts.show(t('calc.noField'), 'warning', 2200);
    }
  }
</script>

<Modal
  label={t('calc.title')}
  width={340}
  onbackdrop={() => (ui.calculator = false)}
  bindings={[
    { keys: 'enter', handler: accept, legend: 'legend.result', allowInInput: true },
    { keys: 'ctrl+enter', handler: paste, legend: 'legend.paste', allowInInput: true },
    { keys: ['escape', 'f9'], handler: () => void (ui.calculator = false), legend: 'legend.close' },
  ]}
>
  <div class="calc">
    <h2 class="th">{t('calc.title')}</h2>
    <input
      class="input mono"
      data-autofocus
      bind:value={expr}
      placeholder="450 * 1.35"
      autocomplete="off"
      spellcheck="false"
      aria-label={t('calc.expression')}
    />
    <output class="out num mono" class:err={!result.ok && expr.trim() !== ''}>
      {#if result.ok}{result.value}{:else if expr.trim() === ''}0{:else}{t(
          `calc.error.${result.reason}`,
        )}{/if}
    </output>
    <ul class="hist">
      {#each history as h (h)}<li class="mono muted">{h}</li>{/each}
    </ul>
    <p class="hint muted">
      <kbd>Enter</kbd>
      {t('calc.hintResult')} · <kbd>Ctrl+Enter</kbd>
      {t('calc.hintPaste')}
    </p>
  </div>
</Modal>

<style>
  .calc {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4);
  }
  .out {
    display: block;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-size: calc(26px * var(--fs-scale));
    font-weight: 600;
    min-height: 48px;
  }
  .out.err {
    font-size: var(--fs-base);
    font-weight: 400;
    color: var(--danger);
    line-height: 32px;
  }
  .hist {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--fs-small);
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
