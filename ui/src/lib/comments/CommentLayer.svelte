<script lang="ts">
  import MessageSquare from '@lucide/svelte/icons/message-square';
  import { onMount } from 'svelte';
  import { prototypeTools } from '../api/client';
  import { t } from '../i18n';
  import { session } from '../session/session.svelte';
  import { tabs } from '../shell/tabs.svelte';
  import { comments, type ComposerContext } from './comments.svelte';
  import CommentComposer from './CommentComposer.svelte';
  import CommentsPanel from './CommentsPanel.svelte';

  const currentScreen = $derived(session.user ? (tabs.active?.screen ?? 'login') : 'login');
  const pins = $derived(
    comments.comments.filter((c) => c.screen === currentScreen && c.status === 'OPEN'),
  );
  const openCount = $derived(comments.comments.filter((c) => c.status === 'OPEN').length);

  function escapeId(id: string): string {
    return typeof CSS !== 'undefined' && typeof CSS.escape === 'function' ? CSS.escape(id) : id;
  }

  function cssPath(element: Element): string {
    const parts: string[] = [];
    let node: Element | null = element;
    let depth = 0;
    while (node && depth < 6) {
      const current: Element = node;
      const tag = current.tagName.toLowerCase();
      const id = current.id ? `#${escapeId(current.id)}` : '';
      const parent = current.parentElement;
      let nth = '';
      if (!id && parent) {
        const siblings = [...parent.children].filter((c) => c.tagName === current.tagName);
        if (siblings.length > 1) nth = `:nth-of-type(${siblings.indexOf(current) + 1})`;
      }
      parts.unshift(`${tag}${id}${nth}`);
      if (id) break;
      node = parent;
      depth += 1;
    }
    return parts.join(' > ');
  }

  function elementText(element: Element): string {
    return (element.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 120);
  }

  function contextFor(event: MouseEvent): ComposerContext {
    const target = event.target instanceof Element ? event.target : null;
    return {
      x: event.clientX,
      y: event.clientY,
      page_x: event.pageX,
      page_y: event.pageY,
      viewport_w: window.innerWidth,
      viewport_h: window.innerHeight,
      selector: target ? cssPath(target) : '',
      // A shipped app never captures what is on the screen: it can be customer data.
      element_text: prototypeTools && target ? elementText(target) : '',
      screen: currentScreen,
      tab_title: session.user ? (tabs.active?.title ?? t('screen.area')) : t('login.title'),
      url: location.href,
    };
  }

  function onContextMenu(event: MouseEvent): void {
    if (!event.ctrlKey) return;
    event.preventDefault();
    comments.startComposer(contextFor(event));
  }

  onMount(() => {
    void comments.load();
    window.addEventListener('contextmenu', onContextMenu, true);
    return () => {
      window.removeEventListener('contextmenu', onContextMenu, true);
      // Switched off in Settings: do not reopen a panel or a half-written comment when it comes back.
      comments.closePanel();
      comments.cancelComposer();
    };
  });
</script>

<button
  type="button"
  class="comment-button"
  aria-label={t('comments.openCount', { count: openCount })}
  aria-expanded={comments.panelOpen}
  title={comments.error || t('comments.openCount', { count: openCount })}
  onclick={() => comments.openPanel()}
>
  <MessageSquare size={15} aria-hidden="true" />
  <span>{t('comments.title')}</span>
  {#if comments.error}
    <span class="error-dot" aria-hidden="true"></span>
  {/if}
  <span class="comment-count">{openCount}</span>
</button>

{#each pins as pin, index (pin.id)}
  <button
    type="button"
    class="pin"
    class:pending={pin.pending}
    style="left: {pin.x}px; top: {pin.y}px;"
    aria-label={t('comments.pin', { n: index + 1, text: pin.text })}
    title={pin.text}
    onclick={() => comments.focusComment(pin)}
  >
    {index + 1}
  </button>
{/each}

{#if comments.composer}
  <CommentComposer context={comments.composer.context} />
{/if}
{#if comments.panelOpen}
  <CommentsPanel />
{/if}

<style>
  .comment-button {
    position: fixed;
    right: var(--sp-4);
    bottom: calc(var(--statusbar-h) + var(--sp-3));
    z-index: var(--z-menu);
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 6px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 999px;
    background: var(--surface);
    box-shadow: var(--shadow-pop);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-xs);
    cursor: pointer;
  }
  .comment-button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .error-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--danger);
  }
  .comment-count {
    min-width: 18px;
    padding: 0 5px;
    border-radius: 999px;
    background: var(--primary);
    color: var(--primary-contrast);
    font-weight: 700;
    text-align: center;
  }
  .pin {
    position: fixed;
    z-index: calc(var(--z-menu) + 1);
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin: -12px 0 0 -12px;
    border: 2px solid var(--surface);
    border-radius: 50% 50% 50% 2px;
    background: var(--focus);
    box-shadow: var(--shadow-pop);
    color: #3a2a0a;
    font: 600 11px/1 var(--font-ui);
    cursor: pointer;
  }
  .pin.pending {
    background: var(--warning);
  }
  .pin:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  :global(.storeline-comment-focus) {
    outline: 3px solid var(--focus) !important;
    outline-offset: 2px !important;
  }
</style>
