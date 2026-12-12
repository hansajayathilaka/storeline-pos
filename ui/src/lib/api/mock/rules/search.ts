import { allWordsPrefix } from '../../../util/text';
import type { Item } from '../../types';

export type ItemRank = 0 | 1 | 2 | 3 | 4;

/**
 * PA-08: exact code > barcode > code prefix > part no. > all-words match.
 * Returns null when the item does not match at all.
 */
export function rankItem(item: Item, query: string, vehicles: string): ItemRank | null {
  const q = query.trim().toUpperCase().replace(/\s+/g, ' ');
  if (q === '') return 4;
  if (item.code === q) return 0;
  if (item.barcodes.includes(query.trim())) return 1;
  if (item.code.startsWith(q)) return 2;
  if (item.part_no !== '' && item.part_no.toUpperCase().startsWith(q)) return 3;
  if (
    allWordsPrefix(
      query,
      `${item.code} ${item.part_no} ${item.description} ${item.make} ${vehicles}`,
    )
  )
    return 4;
  return null;
}
