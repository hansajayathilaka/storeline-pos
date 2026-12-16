<script lang="ts">
  import { api, prototypeTools } from '../api/client';
  import { formatDate, formatTimestamp } from '../format';
  import { t } from '../i18n';
  import { keys } from '../keyboard/manager.svelte';
  import KeyLegend from '../components/KeyLegend.svelte';
  import { session } from '../session/session.svelte';
  import { demo } from './demo.svelte';

  let lastBackup = $state('');
  /** The newest backup run failed or its check did not pass: F20-FR-002 alert in the status bar. */
  let backupAlert = $state(false);
  $effect(() => {
    if (!session.user) return;
    api.admin
      .backups()
      .then((view) => {
        const latest = view.backups
          .filter((b) => b.ok)
          .sort((a, b) => b.finished_at.localeCompare(a.finished_at))[0];
        lastBackup = latest ? formatTimestamp(latest.finished_at) : '';
        const newest = view.backups.slice().sort((a, b) => b.id - a.id)[0];
        backupAlert = newest !== undefined && (!newest.ok || newest.verified === false);
      })
      .catch(() => {
        lastBackup = '';
        backupAlert = false;
      });
  });

  // Priority keys only: the status bar stays readable at 1366, F1 shows everything.
  const legend = $derived(keys.legend(4));
  const role = $derived(session.roleCode ? t(`role.${session.roleCode}`) : '');
</script>

<footer class="bar">
  <div class="left">
    <span class="seg strong">{session.user?.full_name}</span>
    <span class="seg role">{role}</span>
    <span class="seg" title={t('status.businessDate')}>{formatDate(session.businessDate)}</span>
    <span class="seg" class:bad={demo.state.printerOffline}>
      <i class="led" class:off={demo.state.printerOffline}></i>
      {t('status.printer')}: {demo.state.printerOffline ? t('status.offline') : t('status.ready')}
    </span>
    <span class="seg" class:bad={backupAlert} title={backupAlert ? t('status.backupAlert') : ''}>
      {t('status.backup')}: {backupAlert
        ? t('status.backupAlert')
        : lastBackup || t('status.never')}
    </span>
    {#if prototypeTools}
      <span class="badge" title={t('status.prototypeHint')}>{t('status.prototype')}</span>
    {/if}
  </div>
  <div class="right">
    <KeyLegend items={legend} compact />
    <span class="more"><kbd>F1</kbd>{t('status.moreKeys')}</span>
  </div>
</footer>

<style>
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    height: var(--statusbar-h);
    padding: 0 var(--sp-3);
    background: var(--surface-2);
    border-top: 1px solid var(--border);
    font-size: var(--fs-xs);
    flex: none;
  }
  .left,
  .right {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .left {
    gap: var(--sp-3);
    flex: none;
  }
  .right {
    flex: 1;
    justify-content: flex-end;
    gap: var(--sp-3);
    overflow: hidden;
  }
  .more {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
    white-space: nowrap;
    color: var(--text-muted);
  }
  .seg {
    white-space: nowrap;
    color: var(--text-muted);
  }
  .strong {
    color: var(--text);
    font-weight: 600;
  }
  .led {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 3px;
    border-radius: 50%;
    background: var(--success);
  }
  .led.off,
  .bad {
    background: var(--danger);
    color: var(--danger);
  }
  .bad {
    background: transparent;
    font-weight: 600;
  }
  .badge {
    padding: 1px 8px;
    border-radius: 3px;
    background: var(--warning-bg);
    color: var(--warning);
    border: 1px solid var(--warning);
    font-weight: 700;
    letter-spacing: 0.08em;
  }
  /* At counter widths the role is already in the sidebar tooltip; give the key legend room. */
  @media (max-width: 1400px) {
    .role {
      display: none;
    }
  }
</style>
