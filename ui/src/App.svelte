<script lang="ts">
  import { onMount } from 'svelte';
  import CommentLayer from './lib/comments/CommentLayer.svelte';
  import { keys } from './lib/keyboard/manager.svelte';
  import { session } from './lib/session/session.svelte';
  import Shell from './lib/shell/Shell.svelte';
  import LoginScreen from './screens/f01-auth/LoginScreen.svelte';

  let ready = $state(false);

  onMount(() => {
    const detach = keys.attach(window);
    void session.restore().finally(() => (ready = true));
    return detach;
  });
</script>

{#if ready}
  {#if session.user}
    <Shell />
  {:else}
    <LoginScreen />
  {/if}
  <CommentLayer />
{/if}
