/**
 * Permission matching. Granted keys may be wildcards (`sales.quotation.*`, `settings.*`).
 * Required keys may be wildcards too: `settings.*` means "any settings permission".
 */
export function hasPermission(granted: readonly string[], required: string): boolean {
  if (granted.includes(required)) return true;
  for (const g of granted) {
    if (g.endsWith('.*') && required.startsWith(g.slice(0, -1))) return true;
  }
  if (required.endsWith('.*')) {
    const prefix = required.slice(0, -1);
    return granted.some((g) => g.startsWith(prefix));
  }
  return false;
}

/** True when `required` is empty/undefined or at least one entry is granted. */
export function hasAnyPermission(
  granted: readonly string[],
  required?: readonly string[],
): boolean {
  if (!required || required.length === 0) return true;
  return required.some((r) => hasPermission(granted, r));
}
