import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { Item, ItemCard, ItemsUpdateRequest } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Item card state (S17, F04-FR-007/009). */
export class ItemCardState {
  card = $state.raw<ItemCard | null>(null);
  equivalents = $state.raw<Item[]>([]);
  loading = $state(true);
  busy = $state(false);
  error = $state('');

  constructor(private readonly itemId: number) {}

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      const card = await api.items.card(this.itemId);
      this.card = card;
      const ids = card.item.equivalent_ids;
      this.equivalents = await Promise.all(
        ids.map((id) => api.items.get(id).catch(() => null)),
      ).then((rows) => rows.filter((r): r is Item => r !== null));
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  /**
   * F04-FR-004: adds the item's internal barcode and returns it, or null with `error` set. Only the
   * barcode list is refreshed: the row version stays, so a later save still notices other changes.
   */
  async generateBarcode(): Promise<string | null> {
    this.busy = true;
    this.error = '';
    try {
      const { barcode } = await api.direct('items_generate_barcode', { id: this.itemId });
      const card = this.card;
      if (card && !card.item.barcodes.includes(barcode))
        this.card = {
          ...card,
          item: { ...card.item, barcodes: [...card.item.barcodes, barcode] },
        };
      return barcode;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('catalog.barcodeFailed');
      return null;
    } finally {
      this.busy = false;
    }
  }

  async update(req: ItemsUpdateRequest): Promise<string | null> {
    this.busy = true;
    this.error = '';
    try {
      await api.items.update(req);
      await this.load();
      return null;
    } catch (e) {
      const message = isApiError(e) ? e.message : t('catalog.saveFailed');
      this.error = message;
      return message;
    } finally {
      this.busy = false;
    }
  }
}
