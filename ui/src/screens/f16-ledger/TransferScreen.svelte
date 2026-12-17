<script lang="ts">
  // F16-FR-020..022 entry point: the shared voucher screen for one kind.
  import type { ScreenProps } from '../../lib/shell/registry';
  import VoucherScreen from './VoucherScreen.svelte';

  // The screen takes no parameters, so its tab state is unused.
  let { tab: _tab }: ScreenProps = $props();
</script>

<VoucherScreen kind="TRANSFER" />
