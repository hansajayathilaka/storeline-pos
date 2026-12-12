<script lang="ts">
  import type { Snippet } from 'svelte';
  import { keys, type BindingSpec } from '../keyboard/manager.svelte';
  import { focusScreen } from '../shell/ui.svelte';

  interface Props {
    label: string;
    bindings?: BindingSpec[];
    width?: number;
    /** Align to the top third instead of the centre (command palette). */
    top?: boolean;
    onbackdrop?: () => void;
    children: Snippet;
  }
  let { label, bindings = [], width = 480, top = false, onbackdrop, children }: Props = $props();

  let box: HTMLDivElement | undefined = $state();
  const FOCUSABLE =
    'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  // The dialog scope is modal: lower scopes stay silent while it is open.
  $effect(() => keys.mount('dialog', bindings));

  $effect(() => {
    const el = box;
    if (!el) return;
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const first =
      el.querySelector<HTMLElement>('[data-autofocus]') ?? el.querySelector<HTMLElement>(FOCUSABLE);
    (first ?? el).focus();

    function trap(e: KeyboardEvent): void {
      if (e.key !== 'Tab' || !el) return;
      const nodes = [...el.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
        (n) => n.offsetParent !== null || n === document.activeElement,
      );
      if (nodes.length === 0) {
        e.preventDefault();
        return;
      }
      const firstNode = nodes[0];
      const lastNode = nodes[nodes.length - 1];
      if (e.shiftKey && document.activeElement === firstNode) {
        e.preventDefault();
        lastNode?.focus();
      } else if (!e.shiftKey && document.activeElement === lastNode) {
        e.preventDefault();
        firstNode?.focus();
      }
    }
    el.addEventListener('keydown', trap);
    return () => {
      el.removeEventListener('keydown', trap);
      if (previous && previous.isConnected) previous.focus();
      else focusScreen();
    };
  });
</script>

<div
  class="backdrop"
  class:top
  role="presentation"
  onmousedown={(e) => e.target === e.currentTarget && onbackdrop?.()}
>
  <div
    bind:this={box}
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-label={label}
    tabindex="-1"
    style="width: min({width}px, calc(100vw - 32px))"
  >
    {@render children()}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-modal);
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--overlay);
  }
  .backdrop.top {
    align-items: flex-start;
    padding-top: 12vh;
  }
  .dialog {
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    box-shadow: var(--shadow-pop);
    overflow: hidden;
  }
</style>
