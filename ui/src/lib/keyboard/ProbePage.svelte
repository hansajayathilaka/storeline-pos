<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../i18n';
  import { normalizeEvent } from './keys';

  /** Keys the demo needs, with the question "does the browser let the page see and cancel it?" */
  const CANDIDATES: { key: string; note: string }[] = [
    { key: 'ctrl+tab', note: 'probe.note.reserved' },
    { key: 'ctrl+shift+tab', note: 'probe.note.reserved' },
    { key: 'alt+.', note: 'probe.note.fallback' },
    { key: 'alt+,', note: 'probe.note.fallback' },
    { key: 'ctrl+k', note: 'probe.note.palette' },
    { key: 'ctrl+l', note: 'probe.note.lock' },
    { key: 'ctrl+b', note: 'probe.note.menu' },
    { key: 'ctrl+shift+f', note: 'probe.note.feedback' },
    { key: 'ctrl+shift+d', note: 'probe.note.demo' },
    { key: 'f1', note: 'probe.note.fkey' },
    { key: 'f2', note: 'probe.note.fkey' },
    { key: 'f3', note: 'probe.note.fkey' },
    { key: 'f4', note: 'probe.note.fkey' },
    { key: 'f5', note: 'probe.note.reload' },
    { key: 'f6', note: 'probe.note.fkey' },
    { key: 'f8', note: 'probe.note.fkey' },
    { key: 'f9', note: 'probe.note.fkey' },
    { key: 'f10', note: 'probe.note.fkey' },
    ...['s', 'k', 'p', 'c', 'u', 'm', 'a', 'r', 't'].map((l) => ({
      key: `alt+${l}`,
      note: 'probe.note.altModule',
    })),
    ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => ({ key: `alt+${n}`, note: 'probe.note.altDigit' })),
  ];

  interface Seen {
    count: number;
    cancelled: boolean;
  }
  let seen = $state<Record<string, Seen>>({});
  let log = $state<string[]>([]);

  onMount(() => {
    function onKey(e: KeyboardEvent): void {
      const k = normalizeEvent(e);
      // Cancel everything the page can; the result shows what the browser still did on its own.
      e.preventDefault();
      const prev = seen[k] ?? { count: 0, cancelled: false };
      seen[k] = { count: prev.count + 1, cancelled: e.defaultPrevented };
      log = [
        `${new Date().toLocaleTimeString()}  ${k}  (key=${e.key}, code=${e.code})`,
        ...log,
      ].slice(0, 14);
    }
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  });

  const missing = $derived(CANDIDATES.filter((c) => !seen[c.key]).length);

  function copy(): void {
    const rows = CANDIDATES.map((c) => `${c.key}\t${seen[c.key] ? 'received' : 'NOT received'}`);
    void navigator.clipboard?.writeText(`${navigator.userAgent}\n${rows.join('\n')}`);
  }
</script>

<main>
  <h1>{t('probe.title')}</h1>
  <p class="muted">{t('probe.intro')}</p>
  <p>
    <strong>{t('probe.summary', { missing, total: CANDIDATES.length })}</strong>
    <button class="btn" onclick={copy}>{t('probe.copy')}</button>
  </p>
  <div class="grid">
    <ul class="keys">
      {#each CANDIDATES as c (c.key)}
        {@const s = seen[c.key]}
        <li class:ok={s} class:miss={!s}>
          <kbd>{c.key}</kbd>
          <span class="state">
            {s ? t('probe.received', { count: s.count }) : t('probe.waiting')}
          </span>
          <span class="muted note">{t(c.note)}</span>
        </li>
      {/each}
    </ul>
    <pre class="log" aria-label={t('probe.log')}>{log.join('\n')}</pre>
  </div>
</main>

<style>
  main {
    height: 100%;
    overflow: auto;
    padding: var(--sp-6);
  }
  h1 {
    font-size: 22px;
    margin-bottom: var(--sp-2);
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
    gap: var(--sp-5);
    margin-top: var(--sp-3);
  }
  .keys {
    margin: 0;
    padding: 0;
    list-style: none;
    columns: 2;
    column-gap: var(--sp-4);
  }
  li {
    display: grid;
    grid-template-columns: 130px 1fr;
    gap: 2px var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    break-inside: avoid;
    border-left: 3px solid var(--border-strong);
    margin-bottom: 3px;
  }
  li.ok {
    border-left-color: var(--success);
  }
  li.miss .state {
    color: var(--text-faint);
  }
  .note {
    grid-column: 2;
    font-size: var(--fs-xs);
  }
  .log {
    margin: 0;
    padding: var(--sp-3);
    min-height: 240px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    font-family: var(--font-mono);
    font-size: var(--fs-xs);
  }
</style>
