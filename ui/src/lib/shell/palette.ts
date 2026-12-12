import { allWordsPrefix } from '../util/text';

export interface PaletteEntry {
  id: string;
  label: string;
  keywords: string[];
  kind: 'screen' | 'action' | 'item';
  shortcut?: string;
  /** Secondary text, e.g. the module name or item bin. */
  hint?: string;
  run: () => void;
}

/** Lower is better; null = no match. Prefix of the label beats word-prefix beats keyword. */
export function paletteScore(entry: PaletteEntry, query: string): number | null {
  const q = query.trim().toLowerCase();
  if (q === '') return 3;
  const label = entry.label.toLowerCase();
  if (label.startsWith(q)) return 0;
  if (allWordsPrefix(q, entry.label)) return 1;
  if (allWordsPrefix(q, `${entry.label} ${entry.keywords.join(' ')}`)) return 2;
  return null;
}

export function filterPalette(entries: PaletteEntry[], query: string, limit = 12): PaletteEntry[] {
  return entries
    .map((e, i) => ({ e, i, s: paletteScore(e, query) }))
    .filter((r): r is { e: PaletteEntry; i: number; s: number } => r.s !== null)
    .sort((a, b) => a.s - b.s || a.i - b.i)
    .slice(0, limit)
    .map((r) => r.e);
}
