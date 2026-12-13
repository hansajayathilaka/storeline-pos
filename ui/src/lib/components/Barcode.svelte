<script lang="ts">
  interface Props {
    value: string;
    height?: number;
    showValue?: boolean;
    label?: string;
  }
  let { value, height = 40, showValue = true, label = 'Barcode' }: Props = $props();

  // A deterministic EAN-13-style strip: enough for a realistic prototype preview.
  const L: string[] = [
    '0001101',
    '0011001',
    '0010011',
    '0111101',
    '0100011',
    '0110001',
    '0101111',
    '0111011',
    '0110111',
    '0001011',
  ];

  const digits = $derived(value.replace(/\D/g, '').padEnd(13, '0').slice(0, 13));
  const bits = $derived(
    ['101', ...digits.split('').map((d) => L[Number(d)] ?? L[0]!), '101'].join(''),
  );
  const width = $derived(bits.length * 2);
</script>

<div class="barcode">
  <svg
    role="img"
    aria-label="{label} {digits}"
    viewBox="0 0 {width} {height}"
    preserveAspectRatio="none"
  >
    {#each bits.split('') as bit, i (i)}
      {#if bit === '1'}
        <rect x={i * 2} y="0" width="2" {height} fill="currentColor"></rect>
      {/if}
    {/each}
  </svg>
  {#if showValue}<div class="value mono">{digits}</div>{/if}
</div>

<style>
  .barcode {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    color: var(--text);
  }
  svg {
    width: 100%;
    max-width: 180px;
    height: 40px;
    display: block;
  }
  .value {
    font-size: 10px;
    letter-spacing: 0.12em;
  }
</style>
