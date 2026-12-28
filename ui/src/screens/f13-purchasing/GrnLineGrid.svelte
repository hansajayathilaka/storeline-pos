<script lang="ts">
  import type { GrnLine } from '../../lib/api/types';
  import { formatAmount } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { ui } from '../../lib/shell/ui.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';
  import PercentInput from '../../lib/components/PercentInput.svelte';
  import QtyInput from '../../lib/components/QtyInput.svelte';

  interface Props {
    lines: GrnLine[];
    onqty: (lineNo: number, qty: number) => void;
    onprice: (lineNo: number, price: number) => void;
    ondiscount: (lineNo: number, bp: number) => void;
    onmargin: (lineNo: number, bp: number) => void;
    oninsert: () => void;
    ondelete: (lineNo: number) => void;
    onend: () => void;
    allowDecimals: (line: GrnLine) => boolean;
    readonly: boolean;
  }
  let {
    lines,
    onqty,
    onprice,
    ondiscount,
    onmargin,
    oninsert,
    ondelete,
    onend,
    allowDecimals,
    readonly,
  }: Props = $props();

  let grid: HTMLDivElement | undefined = $state();
  let cursorRow = $state(0);

  const COLS = ['qty', 'price', 'disc', 'margin'] as const;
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
    return raw === 'price' || raw === 'disc' || raw === 'margin' ? raw : 'qty';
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
      oninsert();
    } else if (e.key === 'Delete' && (e.ctrlKey || e.metaKey) && !readonly) {
      e.preventDefault();
      const line = lines[row];
      if (!line) return;
      void ui
        .confirm(
          t('grnDoc.deleteTitle'),
          t('grnDoc.deleteMessage', { item: line.item_code }),
          false,
        )
        .then((yes) => {
          if (yes) ondelete(line.line_no);
        });
    } else if (e.key === 'Home' && !e.ctrlKey) {
      e.preventDefault();
      focusCell(row, 'qty');
    } else if (e.key === 'End' && !e.ctrlKey) {
      e.preventDefault();
      focusCell(row, 'margin');
    } else if (e.key === 'Home' && e.ctrlKey) {
      e.preventDefault();
      focusCell(0, 'qty');
    } else if (e.key === 'End' && e.ctrlKey) {
      e.preventDefault();
      focusCell(lines.length - 1, 'margin');
    }
  }
</script>

<div
  class="grid"
  bind:this={grid}
  role="grid"
  tabindex="-1"
  aria-label={t('grnDoc.gridLabel')}
  {onkeydown}
  onfocusin={(e) => (cursorRow = rowOf(e.target))}
>
  <table>
    <thead>
      <tr>
        <th class="n">#</th>
        <th class="item">{t('grid.item')}</th>
        <th>{t('grid.description')}</th>
        <th class="num">{t('grnDoc.qty')}</th>
        <th class="num">{t('grnDoc.supplierPrice')}</th>
        <th class="num">{t('grnDoc.discount')}</th>
        <th class="num">{t('grnDoc.cost')}</th>
        <th class="num">{t('grnDoc.margin')}</th>
        <th class="num">{t('grnDoc.selling')}</th>
        <th class="num">{t('grnDoc.value')}</th>
      </tr>
    </thead>
    <tbody>
      {#each lines as line, i (line.line_no)}
        <tr class:cur={cursorRow === i}>
          <td class="n mono">{line.line_no}</td>
          <td class="item mono" title={line.description}>{line.item_code}</td>
          <td class="desc" title={line.description}>{line.description}</td>
          <td class="num cell" data-row={i} data-col="qty">
            <QtyInput
              label={t('grnDoc.qtyFor', { item: line.item_code })}
              value={line.qty}
              disabled={readonly}
              allowDecimals={allowDecimals(line)}
              onchange={(v) => onqty(line.line_no, v)}
              onenter={() => moveNext(i, 'qty')}
            />
          </td>
          <td class="num cell" data-row={i} data-col="price">
            <MoneyInput
              label={t('grnDoc.priceFor', { item: line.item_code })}
              value={line.supplier_price}
              disabled={readonly}
              onchange={(v) => onprice(line.line_no, v)}
              onenter={() => moveNext(i, 'price')}
            />
          </td>
          <td class="num cell" data-row={i} data-col="disc">
            <PercentInput
              label={t('grnDoc.discountFor', { item: line.item_code })}
              value={line.discount_bp}
              disabled={readonly}
              onchange={(v) => ondiscount(line.line_no, v)}
              onenter={() => moveNext(i, 'disc')}
            />
          </td>
          <td class="num mono">{formatAmount(line.unit_cost)}</td>
          <td class="num cell" data-row={i} data-col="margin">
            <PercentInput
              label={t('grnDoc.marginFor', { item: line.item_code })}
              value={line.margin_bp}
              disabled={readonly}
              onchange={(v) => onmargin(line.line_no, v)}
              onenter={() => moveNext(i, 'margin')}
            />
          </td>
          <td class="num mono">
            {formatAmount(line.selling_price)}
            {#if line.update_price}<span class="tag">{t('grnDoc.priceChange')}</span>{/if}
          </td>
          <td class="num mono">{formatAmount(line.value)}</td>
        </tr>
      {:else}
        <tr class="empty">
          <td colspan="10">{t('grnDoc.gridEmpty')} <kbd>F3</kbd></td>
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
    width: 30px;
  }
  th.item {
    width: 140px;
  }
  th:nth-child(4),
  th:nth-child(5),
  th:nth-child(6),
  th:nth-child(8) {
    width: 94px;
  }
  th:nth-child(7),
  th:nth-child(9) {
    width: 100px;
  }
  th:nth-child(10) {
    width: 104px;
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
  .tag {
    margin-left: 4px;
    padding: 0 4px;
    border-radius: 2px;
    background: var(--warning-bg);
    color: var(--warning);
    font-size: calc(9.5px * var(--fs-scale));
    font-weight: 700;
  }
  .empty td {
    height: 64px;
    text-align: center;
    color: var(--text-muted);
  }
</style>
