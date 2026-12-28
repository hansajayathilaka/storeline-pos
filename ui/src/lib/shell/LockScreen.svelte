<script lang="ts">
  import CredentialsForm from '../components/CredentialsForm.svelte';
  import Lock from '@lucide/svelte/icons/lock';
  import { t } from '../i18n';
  import { session } from '../session/session.svelte';
  import { focusScreen } from './ui.svelte';

  // The credentials form mounts a modal dialog layer, so nothing behind the lock screen reacts to keys (F01-FR-006).

  async function submit(code: string, secret: string): Promise<void> {
    if (code.toUpperCase() === session.user?.code.toUpperCase()) await session.unlock(secret);
    else await session.switchUser(code, secret);
    queueMicrotask(() => requestAnimationFrame(focusScreen));
  }
</script>

<div class="lock" role="dialog" aria-modal="true" aria-label={t('lock.title')}>
  <div class="card">
    <div class="icon"><Lock size={26} /></div>
    <h2>{t('lock.title')}</h2>
    <p class="muted">{t('lock.subtitle', { name: session.user?.full_name ?? '' })}</p>
    <CredentialsForm
      scope="dialog"
      initialCode={session.user?.code ?? ''}
      submitLabel={t('lock.submit')}
      onsubmit={submit}
    />
    <p class="muted hint">{t('lock.hint')}</p>
  </div>
</div>

<style>
  .lock {
    position: fixed;
    inset: 0;
    z-index: 150;
    display: grid;
    place-items: center;
    background: var(--sidebar);
  }
  .card {
    width: min(460px, calc(100% - 32px));
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    padding: var(--sp-6);
    background: var(--surface);
    border-radius: 6px;
    box-shadow: var(--shadow-pop);
  }
  .icon {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    margin-bottom: var(--sp-3);
    border-radius: 50%;
    background: var(--primary-soft);
    color: var(--primary);
  }
  h2 {
    font-size: calc(20px * var(--fs-scale));
  }
  p {
    margin: var(--sp-1) 0 var(--sp-4);
  }
  .hint {
    margin: var(--sp-3) 0 0;
    font-size: var(--fs-xs);
  }
</style>
