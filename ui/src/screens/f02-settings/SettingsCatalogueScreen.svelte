<script lang="ts">
  import { onMount } from 'svelte';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { prototypeTools } from '../../lib/api/client';
  import { commentsSwitch } from '../../lib/comments/commentsSwitch.svelte';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import PercentInput from '../../lib/components/PercentInput.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { TEXT_SIZES, theme, type TextSize } from '../../lib/theme/theme.svelte';
  import { settingsKeys } from './settings.keys';
  import { GENERAL, SettingsState } from './settings.state.svelte';

  let { tab: _tab }: ScreenProps = $props();
  const vm = new SettingsState();
  const canEdit = $derived(session.can('settings.*'));

  onMount(() => void vm.load());

  $effect(() =>
    keys.mount(
      'screen',
      settingsKeys({
        save: () => void save(),
        reload: () => void vm.load(),
      }),
    ),
  );

  /** The backend sends an i18n key (`setting.<key>`); the prototype sends the text itself. */
  const describe = (text: string): string => (text.startsWith('setting.') ? t(text) : text);

  async function save(): Promise<void> {
    if (!canEdit || !inputsReady()) return;
    if (await vm.save()) toasts.show(t('cfg.saved'), 'success');
  }
</script>

<section class="settings">
  <header>
    <div>
      <h1>{t('cfg.title')}</h1>
      <p class="muted">{t('cfg.subtitle')}</p>
    </div>
    {#if canEdit}
      <button class="btn btn-primary" disabled={vm.saving} onclick={() => void save()}>
        {vm.saving ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
      </button>
    {/if}
  </header>

  <div class="tabs" role="tablist" aria-label={t('cfg.title')}>
    {#each vm.modules as module (module)}
      <button
        class="tab"
        class:sel={vm.activeModule === module}
        role="tab"
        aria-selected={vm.activeModule === module}
        onclick={() => vm.setModule(module)}
      >
        {t(`cfg.module.${module}`)}
      </button>
    {/each}
  </div>

  <ErrorPanel message={vm.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('cfg.setting')}</th>
          <th>{t('cfg.description')}</th>
          <th class="value">{t('cfg.value')}</th>
        </tr>
      </thead>
      <tbody>
        {#if vm.activeModule === GENERAL}
          <tr>
            <td class="key">{t('cfg.textSize')}</td>
            <td class="muted">{t('cfg.textSizeHint')}</td>
            <td class="value">
              <select
                class="input"
                aria-label={t('cfg.textSize')}
                value={theme.textSize}
                onchange={(e) => theme.setTextSize(e.currentTarget.value as TextSize)}
              >
                {#each TEXT_SIZES as size (size)}
                  <option value={size}>{t(`textSize.${size}`)}</option>
                {/each}
              </select>
            </td>
          </tr>
          <tr>
            <td class="key">{t('cfg.comments')}</td>
            <td class="muted">
              {t('cfg.commentsHint')}
              {#if !prototypeTools}{t('cfg.commentsPrivacy')}{/if}
            </td>
            <td class="value">
              <input
                type="checkbox"
                aria-label={t('cfg.comments')}
                checked={commentsSwitch.on}
                onchange={(e) => commentsSwitch.set(e.currentTarget.checked)}
              />
            </td>
          </tr>
        {/if}
        {#each vm.visible as s (s.key)}
          <tr class:dirty={vm.dirty[s.key]}>
            <td class="mono key">
              {s.key}
              {#if s.owner_only}<span class="owner">{t('cfg.ownerOnly')}</span>{/if}
            </td>
            <td class="muted">{describe(s.description)}</td>
            <td class="value">
              {#if s.type === 'bool'}
                <input
                  type="checkbox"
                  aria-label={s.key}
                  checked={Boolean(s.value)}
                  disabled={!canEdit}
                  onchange={(e) => vm.setValue(s.key, e.currentTarget.checked)}
                />
              {:else if s.type === 'int'}
                <input
                  class="input num"
                  type="number"
                  min="0"
                  aria-label={s.key}
                  value={Number(s.value)}
                  disabled={!canEdit}
                  onchange={(e) => vm.setValue(s.key, Number(e.currentTarget.value))}
                />
              {:else if s.type === 'pct'}
                <PercentInput
                  label={s.key}
                  value={Number(s.value)}
                  disabled={!canEdit}
                  onchange={(v) => vm.setValue(s.key, v)}
                />
              {:else if s.type === 'enum'}
                <select
                  class="input"
                  aria-label={s.key}
                  value={String(s.value)}
                  disabled={!canEdit}
                  onchange={(e) => vm.setValue(s.key, e.currentTarget.value)}
                >
                  {#each s.options ?? [] as option (option)}
                    <option value={option}>{option}</option>
                  {/each}
                </select>
              {:else if s.type === 'int_list'}
                <input
                  class="input mono"
                  aria-label={s.key}
                  placeholder={t('cfg.listPlaceholder')}
                  value={vm.lists[s.key] ?? ''}
                  disabled={!canEdit}
                  onchange={(e) => vm.setList(s.key, e.currentTarget.value)}
                />
              {:else if s.key === 'labels.price_code_key'}
                <!-- F14-FR-005: ten distinct letters for the digits 0-9. Owner only (the server checks). -->
                <input
                  class="input mono"
                  aria-label={s.key}
                  maxlength="10"
                  value={String(s.value)}
                  disabled={!canEdit}
                  onchange={(e) => vm.setValue(s.key, e.currentTarget.value.trim().toUpperCase())}
                />
                <span class="muted hint">{t('cfg.priceCodeKeyHint')}</span>
              {:else}
                <input
                  class="input"
                  aria-label={s.key}
                  value={String(s.value)}
                  disabled={!canEdit}
                  onchange={(e) => vm.setValue(s.key, e.currentTarget.value)}
                />
              {/if}
            </td>
          </tr>
        {:else}
          {#if vm.activeModule !== GENERAL}
            <tr><td colspan="3" class="empty">{vm.loading ? t('common.loading') : '—'}</td></tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
</section>

<style>
  .settings {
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
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    border-bottom: 1px solid var(--border);
  }
  .tab {
    padding: var(--sp-2) var(--sp-3);
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .tab.sel {
    border-bottom-color: var(--primary);
    color: var(--text);
    font-weight: 600;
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
    padding: var(--sp-1) var(--sp-3);
    min-height: var(--row-h);
    border-bottom: 1px solid var(--border);
    text-align: left;
    vertical-align: middle;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--surface-2);
    height: var(--row-h);
  }
  .key {
    white-space: nowrap;
  }
  .hint {
    display: block;
    font-size: var(--fs-xs);
  }
  .owner {
    margin-left: var(--sp-2);
    padding: 0 6px;
    border-radius: 3px;
    background: var(--warning-bg);
    color: var(--warning);
    font-size: calc(10.5px * var(--fs-scale));
    font-weight: 700;
    font-family: var(--font-ui);
  }
  .value {
    width: 260px;
  }
  .value :global(.input) {
    min-width: 0;
  }
  tr.dirty {
    background: var(--focus-fill);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
</style>
