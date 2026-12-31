<script lang="ts">
  import { onMount } from 'svelte';
  import { commentsSwitch } from './lib/comments/commentsSwitch.svelte';
  import { keys } from './lib/keyboard/manager.svelte';
  import { session } from './lib/session/session.svelte';
  import Shell from './lib/shell/Shell.svelte';
  import LoginScreen from './screens/f01-auth/LoginScreen.svelte';

  /** Feedback comments, loaded only while they are switched on (Settings, General tab; F02-FR-010). */
  const loadCommentLayer = () => import('./lib/comments/CommentLayer.svelte');

  let ready = $state(false);

  /** A saved session wins; otherwise ask the backend whether the first-run Owner set-up is needed. */
  async function boot(): Promise<void> {
    const restored = await session.restore().catch(() => false);
    if (!restored) await session.checkSetup();
  }

  onMount(() => {
    const detach = keys.attach(window);
    void boot().finally(() => (ready = true));
    return detach;
  });
</script>

{#if ready}
  {#if session.user}
    <Shell />
  {:else}
    <LoginScreen />
  {/if}
  {#if commentsSwitch.on}
    {#await loadCommentLayer() then { default: CommentLayer }}
      <CommentLayer />
    {/await}
  {/if}
{/if}
