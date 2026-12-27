<script lang="ts">
  import type { Fitment, FitmentInput, RefData } from '../../lib/api/types';
  import {
    toggleVehicle,
    vehicleFilterOptions,
    vehicleLabel,
    vehicleValue,
  } from '../../lib/catalog/vehicles';
  import MultiSelect from '../../lib/components/MultiSelect.svelte';
  import { t } from '../../lib/i18n';

  interface Props {
    refdata: RefData | null;
    value: FitmentInput[];
    /** Vehicles already saved on the item; a deactivated one stays shown (F04-BR-008). */
    held?: Fitment[];
    disabled?: boolean;
    onchange: (value: FitmentInput[]) => void;
  }
  let { refdata, value, held = [], disabled = false, onchange }: Props = $props();

  const universal: FitmentInput = { brand_id: null, model_id: null, is_universal: true };

  const options = $derived.by(() => {
    const offered = [
      { value: 'u', label: t('catalog.universal') },
      ...vehicleFilterOptions(refdata, t('catalog.allModels')),
    ];
    const known = new Set(offered.map((o) => o.value));
    const inactive = held
      .filter((f) => !known.has(vehicleValue(f)))
      .map((f) => ({
        value: vehicleValue(f),
        label: `${vehicleLabel(f, t('catalog.allModels'), t('catalog.universal'))} (${t('catalog.inactive')})`,
      }));
    return [...offered, ...inactive];
  });

  function fitment(key: string): FitmentInput | undefined {
    if (key === 'u') return universal;
    const id = Number(key.slice(2));
    if (key.startsWith('b:')) return { brand_id: id, model_id: null, is_universal: false };
    const model = refdata?.vehicle_models.find((m) => m.id === id);
    if (model) return { brand_id: model.brand_id, model_id: id, is_universal: false };
    return held.find((f) => vehicleValue(f) === key);
  }

  function toggle(key: string): void {
    const chosen = value.find((f) => vehicleValue(f) === key) ?? fitment(key);
    if (!chosen) return;
    const { brand_id, model_id, is_universal } = chosen;
    onchange(toggleVehicle(value, { brand_id, model_id, is_universal }));
  }
</script>

<MultiSelect
  label={t('catalog.col.vehicles')}
  {options}
  selected={value.map(vehicleValue)}
  {disabled}
  ontoggle={toggle}
/>
