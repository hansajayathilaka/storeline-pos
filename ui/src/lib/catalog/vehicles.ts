import type { ItemsSearchRequest, RefData } from '../api/types';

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
