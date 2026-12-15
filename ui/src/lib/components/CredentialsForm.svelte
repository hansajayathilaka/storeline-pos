<script lang="ts">
  import { onMount } from 'svelte';
  import { api, prototypeTools } from '../api/client';
  import { isApiError } from '../api/transport';
  import type { DemoUser } from '../api/types';
  import { t } from '../i18n';
  import { keys, type Scope } from '../keyboard/manager.svelte';

  interface Props {
    initialCode?: string;
    scope: Extract<Scope, 'screen' | 'dialog'>;
    submitLabel: string;
    /** Throws the backend ApiError on failure. */
    onsubmit: (code: string, secret: string) => Promise<void>;
  }
  let { initialCode = '', scope, submitLabel, onsubmit }: Props = $props();

  let code = $state('');
  let secret = $state('');
  let error = $state('');
  let busy = $state(false);
  let demoUsers = $state<DemoUser[]>([]);
  let codeEl: HTMLInputElement | undefined = $state();
  let secretEl: HTMLInputElement | undefined = $state();

  onMount(() => {
    code = initialCode;
    // Demo accounts exist only in the prototype (VITE_PROTOTYPE); the desktop build never asks.
    if (prototypeTools) {
      api.auth
        .demoUsers()
        .then((u) => (demoUsers = u))
        .catch(() => undefined);
    }
    (initialCode ? secretEl : codeEl)?.focus();
  });

  // Alt+1…5 picks a demo user (prototype convenience; the PINs are printed below).
  $effect(() =>
    prototypeTools
      ? keys.mount(
          scope,
          Array.from({ length: 5 }, (_, i) => ({
            keys: `alt+${i + 1}`,
            handler: () => pick(i),
            legend: i === 0 ? 'legend.pickUser' : undefined,
            display: 'Alt+1…5',
          })),
          // A lock dialog must be modal so nothing behind it reacts; the login page has no layers below it.
          { modal: scope === 'dialog' },
        )
      : undefined,
  );

  function pick(i: number): void {
    const u = demoUsers[i];
    if (!u) return;
    code = u.code;
    secret = '';
    error = '';
    secretEl?.focus();
  }

  async function submit(): Promise<void> {
    if (busy) return;
    if (code.trim() === '') {
      error = t('login.errorCode');
      codeEl?.focus();
      return;
    }
    if (secret === '') {
      error = t('login.errorSecret');
      secretEl?.focus();
      return;
    }
    busy = true;
    error = '';
    try {
      await onsubmit(code.trim(), secret);
    } catch (e) {
      error = isApiError(e) ? e.message : t('login.errorUnknown');
      secret = '';
      secretEl?.focus();
    } finally {
      busy = false;
    }
  }
</script>

<form
  class="form"
  onsubmit={(e) => {
    e.preventDefault();
    void submit();
  }}
>
  <label>
    <span class="th">{t('login.userCode')}</span>
    <input
      bind:this={codeEl}
      class="input mono"
      bind:value={code}
      autocomplete="username"
      autocapitalize="characters"
      spellcheck="false"
      onkeydown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault();
          secretEl?.focus();
        }
      }}
    />
  </label>
  <label>
    <span class="th">{t('login.secret')}</span>
    <input
      bind:this={secretEl}
      class="input mono"
      type="password"
      bind:value={secret}
      autocomplete="current-password"
    />
  </label>
  <p class="error" role="alert" aria-live="assertive">{error}</p>
  <button class="btn btn-primary" type="submit" disabled={busy}>
    {busy ? t('common.wait') : submitLabel} <kbd>Enter</kbd>
  </button>
</form>

{#if demoUsers.length > 0}
  <section class="demo" aria-label={t('login.demoUsers')}>
    <h2 class="th">{t('login.demoUsers')}</h2>
    <table>
      <tbody>
        {#each demoUsers as u, i (u.code)}
          <tr>
            <td><kbd>Alt+{i + 1}</kbd></td>
            <td class="mono">{u.code}</td>
            <td>{u.full_name}</td>
            <td class="muted">{u.role_name}</td>
            <td class="mono pin">{u.pin}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="muted note">{t('login.demoNote')}</p>
  </section>
{/if}

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .error {
    min-height: 20px;
    color: var(--danger);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .demo {
    margin-top: var(--sp-5);
    padding-top: var(--sp-4);
    border-top: 1px dashed var(--border-strong);
  }
  table {
    width: 100%;
    margin-top: var(--sp-2);
    border-collapse: collapse;
    font-size: var(--fs-small);
  }
  td {
    padding: 3px var(--sp-2);
    white-space: nowrap;
  }
  .pin {
    text-align: right;
    letter-spacing: 0.15em;
    font-weight: 600;
  }
  .note {
    margin-top: var(--sp-2);
    font-size: var(--fs-xs);
  }
</style>
