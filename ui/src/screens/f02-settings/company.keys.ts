import type { BindingSpec } from '../../lib/keyboard/manager.svelte';

export interface CompanyKeyActions {
  save: () => void;
  preview: () => void;
  reload: () => void;
}

export function companyKeys(a: CompanyKeyActions): BindingSpec[] {
  return [
    { keys: 'f5', handler: a.save, legend: 'legend.save' },
    { keys: 'f8', handler: a.preview, legend: 'legend.print' },
    { keys: 'alt+r', handler: a.reload, legend: 'legend.refresh' },
  ];
}
