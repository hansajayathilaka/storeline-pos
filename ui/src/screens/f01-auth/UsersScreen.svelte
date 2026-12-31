<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { User } from '../../lib/api/types';
  import { formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { ui } from '../../lib/shell/ui.svelte';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { usersKeys } from './users.keys';
  import { UsersState } from './users.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new UsersState(untrack(() => tab.state));
  const canManage = $derived(session.can('users.*'));
  let tableEl: HTMLElement | undefined = $state();

  let dialogOpen = $state(false);
  let mode = $state<'create' | 'edit'>('create');
  let editId = $state(0);
  let code = $state('');
  let fullName = $state('');
  let roleCode = $state('CASHIER');
  let pin = $state('');
  let formError = $state('');

  onMount(() => void vm.load());

  $effect(() =>
    keys.mount(
      'screen',
      usersKeys({
        move: (d) => {
          vm.setCursor(vm.cursor + d);
          void focusRow();
        },
        first: () => {
          vm.setCursor(0);
          void focusRow();
        },
        last: () => {
          vm.setCursor(vm.rows.length - 1);
          void focusRow();
        },
        open: () => openEdit(vm.rows[vm.cursor]),
        create: () => openCreate(),
        refresh: () => void vm.load(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }

  function roleName(user: User): string {
    const code = user.role_codes[0] ?? '';
    return vm.roles.find((r) => r.code === code)?.name ?? code;
  }

  function openCreate(): void {
    if (!canManage) return;
    mode = 'create';
    editId = 0;
    code = '';
    fullName = '';
    roleCode = vm.roles.find((r) => r.code === 'CASHIER')?.code ?? vm.roles[0]?.code ?? 'CASHIER';
    pin = '';
    formError = '';
    dialogOpen = true;
  }

  function openEdit(user: User | undefined): void {
    if (!user || !canManage) return;
    mode = 'edit';
    editId = user.id;
    code = user.code;
    fullName = user.full_name;
    roleCode = user.role_codes[0] ?? '';
    pin = '';
    formError = '';
    dialogOpen = true;
  }

  async function save(): Promise<void> {
    formError = '';
    if (!/^[A-Z0-9-]{2,20}$/i.test(code.trim())) {
      formError = t('usr.codeInvalid');
      return;
    }
    if (fullName.trim() === '') {
      formError = t('usr.nameRequired');
      return;
    }
    if (mode === 'create') {
      if (!/^\d{4,6}$/.test(pin) || pin === code.trim().toUpperCase()) {
        formError = t('usr.pinInvalid');
        return;
      }
      const user = await vm.create({
        code: code.trim().toUpperCase(),
        full_name: fullName.trim(),
        role_codes: [roleCode],
        secret: pin,
      });
      if (!user) {
        formError = vm.error;
        return;
      }
      dialogOpen = false;
      toasts.show(t('usr.created', { code: user.code }), 'success');
      return;
    }
    const user = await vm.update({
      id: editId,
      full_name: fullName.trim(),
      role_codes: [roleCode],
    });
    if (!user) {
      formError = vm.error;
      return;
    }
    dialogOpen = false;
    toasts.show(t('usr.saved'), 'success');
  }

  const locked = (user: User | undefined): boolean =>
    !!user?.locked_until && Date.parse(user.locked_until) > Date.now();

  async function unlock(): Promise<void> {
    try {
      await api.direct('users_unlock', { id: editId });
      dialogOpen = false;
      toasts.show(t('usr.unlocked'), 'success');
      void vm.load();
    } catch (e) {
      formError = isApiError(e) ? e.message : t('usr.failed');
    }
  }

  async function deactivate(): Promise<void> {
    const user = vm.rows.find((u) => u.id === editId);
    if (!user) return;
    const yes = await ui.confirm(
      t('usr.deactivateTitle'),
      t('usr.deactivateMessage', { name: user.full_name }),
      false,
    );
    if (!yes) return;
    if (await vm.deactivate(user.id)) {
      dialogOpen = false;
      toasts.show(t('usr.deactivated'), 'success');
    } else {
      formError = vm.error;
    }
  }

  async function resetPin(): Promise<void> {
    if (!/^\d{4,6}$/.test(pin)) {
      formError = t('usr.pinInvalid');
      return;
    }
    if (await vm.resetSecret(editId, pin)) {
      pin = '';
      formError = '';
      toasts.show(t('usr.resetDone'), 'success');
    } else {
      formError = vm.error;
    }
  }
</script>

<section class="users">
  <header>
    <div>
      <h1>{t('usr.title')}</h1>
      <p class="muted">{t('usr.subtitle')}</p>
    </div>
    {#if canManage}
      <button class="btn btn-primary" onclick={openCreate}>
        {t('usr.new')} <kbd>Ins</kbd>
      </button>
    {/if}
  </header>

  <ErrorPanel message={vm.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('usr.code')}</th>
          <th>{t('usr.name')}</th>
          <th>{t('usr.role')}</th>
          <th>{t('usr.status')}</th>
          <th>{t('usr.lastLogin')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each vm.rows as user, i (user.id)}
          <tr
            data-row={i}
            tabindex={i === vm.cursor ? 0 : -1}
            class:cur={i === vm.cursor}
            onfocus={() => vm.setCursor(i)}
            onclick={() => openEdit(user)}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                openEdit(user);
              }
            }}
          >
            <td class="mono">{user.code}</td>
            <td>
              {user.full_name}
              {#if user.id === session.user?.id}<span class="you">({t('usr.you')})</span>{/if}
            </td>
            <td>{roleName(user)}</td>
            <td>
              <span class="pill" class:on={user.is_active}>
                {user.is_active ? t('usr.active') : t('usr.inactive')}
              </span>
              {#if locked(user)}<span class="pill">{t('usr.locked')}</span>{/if}
            </td>
            <td class="mono small">
              {user.last_login_at ? formatTimestamp(user.last_login_at) : t('usr.never')}
            </td>
          </tr>
        {:else}
          <tr>
            <td colspan="5" class="empty">{vm.loading ? t('common.loading') : t('usr.empty')}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd> · <kbd>Enter</kbd>
    {t('usr.open')} · <kbd>Ins</kbd>
    {t('legend.newUser')}
  </p>
</section>

{#if dialogOpen}
  <Modal
    label={mode === 'create' ? t('usr.create') : t('usr.edit')}
    width={560}
    onbackdrop={() => (dialogOpen = false)}
    bindings={[
      { keys: 'escape', handler: () => (dialogOpen = false), legend: 'legend.cancel' },
      { keys: 'f5', handler: () => void save(), legend: 'legend.save' },
    ]}
  >
    <div class="dialog">
      <h2>{mode === 'create' ? t('usr.create') : t('usr.edit')}</h2>
      <div class="grid">
        <label>
          <span class="th">{t('usr.code')}</span>
          <input class="input mono" data-autofocus bind:value={code} disabled={mode === 'edit'} />
        </label>
        <label>
          <span class="th">{t('usr.role')}</span>
          <select class="input" aria-label={t('usr.role')} bind:value={roleCode}>
            {#each vm.roles as role (role.code)}
              <option value={role.code}>{role.name}</option>
            {/each}
          </select>
        </label>
        <label class="span2">
          <span class="th">{t('usr.name')}</span>
          <input class="input" bind:value={fullName} />
        </label>
        {#if mode === 'create'}
          <label class="span2">
            <span class="th">{t('usr.pin')}</span>
            <input class="input mono" inputmode="numeric" bind:value={pin} />
            <span class="muted tiny">{t('usr.pinHint')}</span>
          </label>
        {:else}
          <div class="span2 pinrow">
            <label>
              <span class="th">{t('usr.newPin')}</span>
              <input class="input mono" inputmode="numeric" bind:value={pin} />
            </label>
            <button class="btn" disabled={vm.busy} onclick={() => void resetPin()}>
              {t('usr.resetPin')}
            </button>
          </div>
        {/if}
      </div>
      <p class="error" role="alert">{formError}</p>
      <div class="actions">
        {#if mode === 'edit'}
          <button class="btn danger" disabled={vm.busy} onclick={() => void deactivate()}>
            {t('usr.deactivate')}
          </button>
          {#if locked(vm.rows.find((u) => u.id === editId))}
            <button class="btn" onclick={() => void unlock()}>{t('usr.unlock')}</button>
          {/if}
        {/if}
        <span class="spacer"></span>
        <button class="btn" onclick={() => (dialogOpen = false)}>
          {t('common.cancel')} <kbd>Esc</kbd>
        </button>
        <button class="btn btn-primary" disabled={vm.busy} onclick={() => void save()}>
          {vm.busy ? t('common.wait') : t('common.save')}
        </button>
      </div>
    </div>
  </Modal>
{/if}

<style>
  .users {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    min-width: 0;
    padding: var(--sp-4) var(--sp-5);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 0 var(--sp-3);
    height: var(--row-h);
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--surface-2);
  }
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  tbody tr {
    cursor: pointer;
  }
  .you {
    margin-left: var(--sp-1);
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }
  .pill {
    display: inline-block;
    padding: 0 6px;
    border-radius: 3px;
    background: var(--surface-3);
    color: var(--text-muted);
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
    text-transform: uppercase;
  }
  .pill.on {
    background: var(--success-bg);
    color: var(--success);
  }
  .small {
    font-size: var(--fs-xs);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5);
  }
  .dialog h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2) var(--sp-3);
  }
  .grid label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .span2 {
    grid-column: 1 / -1;
  }
  .pinrow {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-2);
  }
  .pinrow label {
    flex: 1;
  }
  .tiny {
    font-size: var(--fs-xs);
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .spacer {
    flex: 1;
  }
  .danger {
    border-color: var(--danger);
    color: var(--danger);
  }
</style>
