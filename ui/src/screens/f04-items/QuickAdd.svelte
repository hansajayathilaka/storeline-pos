<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { RefListEntry, RefListKind } from '../../lib/api/types';
  import RefEntryDialog from '../f03-refdata/RefEntryDialog.svelte';

  interface Props {
    kind: RefListKind;
    onsaved: (entry: RefListEntry) => void;
    /** Also reached after a brand was added and the model was then cancelled. */
    onclose: () => void;
  }
  let { kind, onsaved, onclose }: Props = $props();

  let parents = $state.raw<RefListEntry[]>([]);
  let brands = $state.raw<RefListEntry[]>([]);

  // The form under this dialog stays as typed (F03-FR-006).
  onMount(() => {
    if (kind === 'CATEGORY')
      void api.refdata.entries({ kind }).then((e) => (parents = e));
    if (kind === 'VEHICLE_MODEL')
      void api.refdata.entries({ kind: 'VEHICLE_BRAND' }).then((e) => (brands = e));
  });
</script>

<RefEntryDialog {kind} {parents} {brands} allowNewBrand {onsaved} {onclose} />
