/** Lower-case alphanumeric words. */
export function words(text: string): string[] {
  return text
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
}

/** Every query word must be the start of some word in the haystack ("chain disc" finds "Chain … Discover 125"). */
export function allWordsPrefix(query: string, haystack: string): boolean {
  const q = words(query);
  if (q.length === 0) return true;
  const h = words(haystack);
  return q.every((w) => h.some((x) => x.startsWith(w)));
}
