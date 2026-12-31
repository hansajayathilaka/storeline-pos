import type { CommentRecord, CommentsRemote } from './comments.svelte';
import { API_KEY, PROJECT_ID } from './project';

/**
 * The feedback comments of a shipped app. It can only send: `firestore.rules` lets nobody read, change or
 * delete a shop's comment through the API. Plain `fetch`, so the Firebase SDK stays out of the build.
 */
const ENDPOINT = `https://firestore.googleapis.com/v1/projects/${PROJECT_ID}/databases/(default)/documents/shop_comments`;
const TIMEOUT_MS = 15_000;

/**
 * The only fields that leave the shop (F02-FR-010). The clicked text, the tab title and the address can
 * hold customer data, so they are not here. `firestore.rules` accepts exactly these fields.
 */
const TEXT_FIELDS = ['text', 'created_at', 'user_code', 'user_name', 'screen', 'selector'] as const;
const NUMBER_FIELDS = ['x', 'y', 'viewport_w', 'viewport_h'] as const;

type FirestoreValue = { stringValue: string } | { integerValue: string };

export function shopFields(record: CommentRecord): Record<string, FirestoreValue> {
  const fields: Record<string, FirestoreValue> = {};
  for (const key of TEXT_FIELDS) fields[key] = { stringValue: record[key] };
  for (const key of NUMBER_FIELDS) fields[key] = { integerValue: String(Math.round(record[key])) };
  return fields;
}

export const shopRemote: CommentsRemote = {
  list: () => Promise.resolve(null),

  async add(record: CommentRecord): Promise<void> {
    const query = new URLSearchParams({ documentId: record.id, key: API_KEY });
    const response = await fetch(`${ENDPOINT}?${query}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ fields: shopFields(record) }),
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    // 409: an earlier try arrived but its answer was lost.
    if (!response.ok && response.status !== 409) throw new Error(`HTTP ${response.status}`);
  },

  // Resolve and delete only change this computer's copy.
  update: () => Promise.resolve(),
  remove: () => Promise.resolve(),
};
