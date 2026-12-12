<script lang="ts">
  import { toasts } from '../shell/toasts.svelte';
</script>

<div class="stack" aria-live="polite">
  {#each toasts.items as toast (toast.id)}
    <div class="toast {toast.tone}" role="status">{toast.text}</div>
  {/each}
</div>

<style>
  .stack {
    position: fixed;
    right: var(--sp-4);
    bottom: calc(var(--statusbar-h) + var(--sp-3));
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    align-items: flex-end;
    pointer-events: none;
  }
  .toast {
    max-width: 420px;
    padding: var(--sp-2) var(--sp-4);
    border-radius: var(--radius);
    border: 1px solid var(--border-strong);
    border-left-width: 4px;
    background: var(--surface);
    box-shadow: var(--shadow-pop);
    font-size: var(--fs-small);
  }
  .info {
    border-left-color: var(--info);
  }
  .success {
    border-left-color: var(--success);
  }
  .warning {
    border-left-color: var(--warning);
  }
  .danger {
    border-left-color: var(--danger);
  }
</style>
