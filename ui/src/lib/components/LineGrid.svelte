<script lang="ts">
  import type { InvoiceLine } from '../api/types';
  import { formatAmount, formatQty } from '../format';
  import { t } from '../i18n';
  import { ui } from '../shell/ui.svelte';
  import DiscountInput from './DiscountInput.svelte';
  import MoneyInput from './MoneyInput.svelte';
  import QtyInput from './QtyInput.svelte';

  export interface LineMeta {
    on_hand?: number;
    bin?: string;
    last_cost?: number;
    margin_bp?: number;
  }

  interface Props {
    lines: InvoiceLine[];
    meta: Record<number, LineMeta>;
    onqty: (lineNo: number, qty: number) => void;
    onprice: (lineNo: number, price: number) => void;
    ondiscount: (lineNo: number, bp: number, amount: number) => void;
    oninsert: (index: number) => void;
    ondelete: (lineNo: number) => void;
    onend: () => void;
    allowDecimals: (line: InvoiceLine) => boolean;
    canSeeCost: boolean;
    onfocusrow?: (index: number) => void;
  }
  let {
    lines,
    meta,
    onqty,
    onprice,
    ondiscount,
    oninsert,
    ondelete,
    onend,
    allowDecimals,
    canSeeCost,
    onfocusrow,
  }: Props = $props();

  let grid: HTMLDivElement | undefined = $state();
  let cursorRow = $state(0);

  const COLS = ['qty', 'price', 'disc'] as const;
  type Col = (typeof COLS)[number];

  export function focusCell(index: number, col: Col = 'qty'): void {
    const el = grid?.querySelector<HTMLInputElement>(
      `[data-row="${index}"][data-col="${col}"] input`,
    );
    if (el) {
      el.focus();
      el.select();
    }
  }

  function moveNext(index: number, col: Col): void {
    const at = COLS.indexOf(col);
    if (at >= 0 && at < COLS.length - 1) {
      focusCell(index, COLS[at + 1] ?? 'qty');
    } else if (index + 1 < lines.length) {
      focusCell(index + 1, 'qty');
    } else {
      onend();
    }
  }

  function moveRow(index: number, delta: number, col: Col): void {
    const next = Math.max(0, Math.min(lines.length - 1, index + delta));
    focusCell(next, col);
  }

  function colOf(el: EventTarget | null): Col {
    const raw = el instanceof HTMLElement ? el.closest<HTMLElement>('[data-col]')?.dataset.col : '';
    return raw === 'price' || raw === 'disc' ? raw : 'qty';
  }

  function rowOf(el: EventTarget | null): number {
    const raw =
      el instanceof HTMLElement ? el.closest<HTMLElement>('[data-row]')?.dataset.row : undefined;
    const n = Number(raw ?? 0);
    return Number.isFinite(n) ? n : 0;
  }

  function onkeydown(e: KeyboardEvent): void {
    const row = rowOf(e.target);
    cursorRow = row;
    const col = colOf(e.target);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      moveRow(row, 1, col);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      moveRow(row, -1, col);
    } else if (e.key === 'Insert') {
      e.preventDefault();
      oninsert(row);
    } else if (e.key === 'Delete' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      const line = lines[row];
      if (!line) return;
      void ui
        .confirm(t('grid.deleteTitle'), t('grid.deleteMessage', { item: line.item_code }), false)
        .then((yes) => {
          if (yes) ondelete(line.line_no);
        });
    } else if (e.key === 'Home' && !e.ctrlKey) {
      e.preventDefault();
      focusCell(row, 'qty');
    } else if (e.key === 'End' && !e.ctrlKey) {
      e.preventDefault();
      focusCell(row, 'disc');
    } else if (e.key === 'Home' && e.ctrlKey) {
      e.preventDefault();
      focusCell(0, 'qty');
    } else if (e.key === 'End' && e.ctrlKey) {
      e.preventDefault();
      focusCell(lines.length - 1, 'disc');
    }
  }
</script>

<div
  class="grid"
  bind:this={grid}
  role="grid"
  tabindex="-1"
  aria-label={t('grid.label')}
  {onkeydown}
  onfocusin={(e) => {
    const r = rowOf(e.target);
    cursorRow = r;
    onfocusrow?.(r);
  }}
>
  <table>
    <thead>
      <tr>
        <th class="n">#</th>
        <th class="item">{t('grid.item')}</th>
        <th>{t('grid.description')}</th>
        <th class="num">{t('grid.qty')}</th>
        <th class="num">{t('grid.price')}</th>
        <th class="num">{t('grid.disc')}</th>
        <th class="num">{t('grid.amount')}</th>
        <th class="num">{t('grid.onHand')}</th>
        {#if canSeeCost}<th class="num">{t('grid.cost')}</th>{/if}
      </tr>
    </thead>
    <tbody>
      {#each lines as line, i (line.line_no)}
        {@const info = meta[line.item_id] ?? {}}
        <tr class:cur={cursorRow === i}>
          <td class="n mono">{line.line_no}</td>
          <td class="item mono" title={line.description}>{line.item_code}</td>
          <td class="desc" title={line.description}>{line.description}</td>
          <td class="num cell" data-row={i} data-col="qty">
            <QtyInput
              label={t('grid.qtyFor', { item: line.item_code })}
              value={line.qty}
              allowDecimals={allowDecimals(line)}
              onchange={(v) => onqty(line.line_no, v)}
              onenter={() => moveNext(i, 'qty')}
            />
          </td>
          <td class="num cell" data-row={i} data-col="price">
            <MoneyInput
              label={t('grid.priceFor', { item: line.item_code })}
              value={line.unit_price}
              onchange={(v) => onprice(line.line_no, v)}
              onenter={() => moveNext(i, 'price')}
            />
          </td>
          <td class="num cell" data-row={i} data-col="disc">
            <DiscountInput
              label={t('grid.discFor', { item: line.item_code })}
              bp={line.discount_bp}
              amount={line.discount_amount}
              onchange={(bp, amount) => ondiscount(line.line_no, bp, amount)}
              onenter={() => moveNext(i, 'disc')}
            />
          </td>
          <td class="num mono">{formatAmount(line.amount)}</td>
          <td class="num mono">{info.on_hand !== undefined ? formatQty(info.on_hand) : '—'}</td>
          {#if canSeeCost}
            <td class="num mono">
              {line.cost_amount !== undefined ? formatAmount(line.cost_amount) : '—'}
            </td>
          {/if}
        </tr>
      {:else}
        <tr class="empty">
          <td colspan={canSeeCost ? 9 : 8}>
            {t('grid.empty')} <kbd>F3</kbd>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .grid {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: auto;
    min-height: 0;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }
  th,
  td {
    padding: 0 var(--sp-2);
    height: var(--row-h);
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  th {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--surface-2);
  }
  th:nth-child(1) {
    width: 32px;
  }
  th.item {
    width: 150px;
  }
  th:nth-child(4),
  th:nth-child(5) {
    width: 104px;
  }
  th:nth-child(6) {
    width: 104px;
  }
  th:nth-child(7) {
    width: 112px;
  }
  th:nth-child(8),
  th:nth-child(9) {
    width: 80px;
  }
  tbody tr.cur {
    background: var(--surface-2);
  }
  td.cell {
    padding: 0 2px;
  }
  .cell :global(.input) {
    height: 26px;
    border-color: transparent;
    background: transparent;
    text-align: right;
  }
  .cell :global(.input:focus) {
    border-color: var(--focus);
    background: var(--surface);
  }
  .n {
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }
  .desc {
    color: var(--text-muted);
    font-size: var(--fs-small);
  }
  .empty td {
    height: 64px;
    text-align: center;
    color: var(--text-muted);
  }
</style>
