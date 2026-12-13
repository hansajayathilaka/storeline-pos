<script lang="ts">
  import type { FieldError } from '../api/types';

  interface Props {
    message?: string;
    errors?: FieldError[];
  }
  let { message, errors = [] }: Props = $props();
</script>

{#if message || errors.length > 0}
  <div class="panel" role="alert">
    {#if message}<p>{message}</p>{/if}
    {#if errors.length > 0}
      <ul>
        {#each errors as e, i (e.code + String(e.line_no ?? '') + i)}
          <li>
            {#if e.line_no !== undefined}<span class="line">Line {e.line_no}</span>{/if}
            {e.message}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<style>
  .panel {
    margin: 0 var(--sp-4);
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--danger);
    border-left-width: 4px;
    border-radius: var(--radius);
    background: var(--danger-bg);
    color: var(--danger);
    font-size: var(--fs-small);
  }
  p {
    margin: 0;
  }
  ul {
    margin: 0;
    padding-left: var(--sp-4);
  }
  .line {
    font-weight: 600;
    margin-right: var(--sp-2);
  }
</style>
