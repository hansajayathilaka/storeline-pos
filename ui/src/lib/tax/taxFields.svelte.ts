// The tax switch and the line tax codes, read once per screen (F17-FR-001). Tax off: the item and
// party tax fields stay hidden and no tax code is loaded. A failed read (no settings.view) reads as
// tax off, so the screens never offer a field the user cannot save.
import { api } from '../api/client';
import type { TaxCode } from '../api/types';

class TaxFields {
  enabled = $state(false);
  codes = $state.raw<TaxCode[]>([]);

  async load(): Promise<void> {
    try {
      const settings = await api.tax.settings();
      this.enabled = settings.enabled;
      this.codes = settings.enabled ? (await api.tax.codes({ include_inactive: true })).codes : [];
    } catch {
      this.enabled = false;
      this.codes = [];
    }
  }
}

/** The shared tax-fields state (one per app). */
export const taxFields = new TaxFields();
