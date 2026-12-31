import type { Fitment, FitmentInput, ItemsSearchRequest, RefData } from '../api/types';

/** The single-select vehicle filter (F04 §5): "all models" of each brand, then each model. */
export function vehicleFilterOptions(
  refdata: RefData | null,
  allModels: string,
): { value: string; label: string }[] {
  if (!refdata) return [];
  return refdata.vehicle_brands.flatMap((b) => [
    { value: `b:${b.id}`, label: `${b.name} (${allModels})` },
    ...refdata.vehicle_models
      .filter((m) => m.brand_id === b.id)
      .map((m) => ({ value: `m:${m.id}`, label: `${b.name} ${m.model}` })),
  ]);
}

/** The search fields for the filters' select values; a blank value filters nothing. */
export function searchFilters(
  category: string,
  make: string,
  vehicle: string,
): Pick<ItemsSearchRequest, 'category_id' | 'make_id' | 'vehicle_model_id' | 'vehicle_brand_id'> {
  const id = Number(vehicle.slice(2));
  return {
    ...(category !== '' ? { category_id: Number(category) } : {}),
    ...(make !== '' ? { make_id: Number(make) } : {}),
    ...(vehicle.startsWith('m:') ? { vehicle_model_id: id } : {}),
    ...(vehicle.startsWith('b:') ? { vehicle_brand_id: id } : {}),
  };
}

/** The small line under an item in a lookup list: its make and, if the shop uses them, its vehicles. */
export function itemMeta(item: { make: string; vehicles: string }, showVehicles: boolean): string {
  return showVehicles ? `${item.make} · ${item.vehicles}` : item.make;
}

/** A vehicle as a multi-select value: `u` universal, `b:<brand id>` all models, `m:<model id>`. */
export function vehicleValue(f: FitmentInput): string {
  if (f.is_universal) return 'u';
  return f.model_id === null ? `b:${f.brand_id}` : `m:${f.model_id}`;
}

export function vehicleLabel(f: Fitment, allModels: string, universal: string): string {
  if (f.is_universal) return universal;
  return f.model === null ? `${f.brand} (${allModels})` : `${f.brand} ${f.model}`;
}

/**
 * Add the vehicle, or remove it when already chosen. Overlaps are collapsed for immediate
 * feedback (F04-BR-006); the backend applies the rule again and its result is what is kept.
 */
export function toggleVehicle(chosen: FitmentInput[], next: FitmentInput): FitmentInput[] {
  const value = vehicleValue(next);
  const rest = chosen.filter((f) => vehicleValue(f) !== value);
  if (rest.length < chosen.length) return rest;
  if (next.is_universal) return [next];
  const specific = chosen.filter((f) => !f.is_universal);
  if (next.model_id === null)
    return [...specific.filter((f) => f.brand_id !== next.brand_id), next];
  const covered = specific.some((f) => f.model_id === null && f.brand_id === next.brand_id);
  return covered ? chosen : [...specific, next];
}
