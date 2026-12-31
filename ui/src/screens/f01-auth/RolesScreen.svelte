<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import RoleDialog from './RoleDialog.svelte';
  import { rolesKeys } from './roles.keys';
  import { RolesState } from './roles.state.svelte';

  let { tab: _tab }: ScreenProps = $props();
  const vm = new RolesState();
  const canEdit = $derived(session.can('roles.*'));

  let createOpen = $state(false);

  onMount(() => void vm.load());

  $effect(() =>
    keys.mount(
      'screen',
      rolesKeys({
        move: (dRow, dCol) => vm.move(dRow, dCol),
        toggle: () => {
          if (canEdit) vm.toggle();
        },
        save: () => void save(),
        reload: () => void vm.load(),
        create: () => (createOpen = canEdit),
      }),
    ),
  );

  async function save(): Promise<void> {
    if (!canEdit) return;
    const count = await vm.save();
    if (count > 0) toasts.show(t('rol.saved'), 'success');
  }

  function checked(permission: string, rolePermissions: string[]): boolean {
    return rolePermissions.includes(permission);
  }
</script>

<section class="roles">
  <header>
    <div>
      <h1>{t('rol.title')}</h1>
      <p class="muted">{t('rol.subtitle')}</p>
    </div>
    {#if canEdit}
      <button class="btn" onclick={() => (createOpen = true)}>{t('rol.new')} <kbd>Ins</kbd></button>
      <button class="btn btn-primary" disabled={vm.saving} onclick={() => void save()}>
        {vm.saving ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
      </button>
    {/if}
  </header>

  <ErrorPanel message={vm.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th class="perm">{t('rol.permission')}</th>
          {#each vm.roles as role (role.code)}
            <th class="role">{role.name}</th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each vm.catalogue as permission, i (permission.key)}
          {@const prev = vm.catalogue[i - 1]}
          {#if i === 0 || prev?.module !== permission.module}
            <tr class="group">
              <td colspan={vm.roles.length + 1}>{t(`rol.group.${permission.module}`)}</td>
            </tr>
          {/if}
          <tr>
            <td class="perm">
              <div class="permcell">
                <span class="mono">{permission.key}</span>
                <span class="desc">{permission.description}</span>
              </div>
            </td>
            {#each vm.roles as role, c (role.code)}
              {@const on = checked(permission.key, role.permissions)}
              <td class="cellwrap" class:cur={vm.row === i && vm.col === c}>
                <button
                  class="cell"
                  class:on
                  role="checkbox"
                  aria-checked={on}
                  aria-label={`${role.name}: ${permission.key}`}
                  onclick={() => {
                    if (canEdit) {
                      vm.setCursor(i, c);
                      vm.toggle(i, c);
                    }
                  }}
                >
                  {#if on}<span aria-hidden="true">✓</span>{/if}
                </button>
              </td>
            {/each}
          </tr>
        {:else}
          <tr>
            <td colspan={Math.max(2, vm.roles.length + 1)} class="empty">
              {vm.loading ? t('common.loading') : '—'}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <p class="muted hint">
    <kbd>←↑↓→</kbd>
    {t('legend.move')} · <kbd>Space</kbd>
    {t('legend.toggle')} · <kbd>F5</kbd>
    {t('legend.save')}
  </p>
</section>

{#if createOpen}
  <RoleDialog
    roles={vm.roles}
    onclose={() => (createOpen = false)}
    onsaved={(name) => {
      createOpen = false;
      toasts.show(t('rol.created', { name }), 'success');
      void vm.load();
    }}
  />
{/if}

<style>
  .roles {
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
    z-index: 1;
  }
  th.role {
    text-align: center;
  }
  th.perm {
    min-width: 360px;
  }
  tr.group td {
    height: 26px;
    background: var(--surface-2);
    color: var(--text-muted);
    font-size: var(--fs-xs);
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .permcell {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  .desc {
    color: var(--text-muted);
    font-size: var(--fs-xs);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cellwrap {
    text-align: center;
    padding: 0;
  }
  .cellwrap.cur {
    background: var(--focus-fill);
    box-shadow: inset 0 0 0 2px var(--focus);
  }
  .cell {
    width: 100%;
    height: calc(var(--row-h) - 1px);
    border: 0;
    background: transparent;
    cursor: pointer;
    color: var(--success);
    font-size: calc(15px * var(--fs-scale));
    font-weight: 700;
  }
  .cell.on {
    background: var(--success-bg);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
