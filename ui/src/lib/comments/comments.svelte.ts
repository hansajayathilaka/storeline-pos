import { t } from '../i18n';
import { session } from '../session/session.svelte';
import { getDb } from './firebase';
import { shopRemote } from './shopRemote';

export type CommentStatus = 'OPEN' | 'RESOLVED';

export interface CommentRecord {
  id: string;
  text: string;
  created_at: string;
  user_code: string;
  user_name: string;
  screen: string;
  tab_title: string;
  url: string;
  x: number;
  y: number;
  page_x: number;
  page_y: number;
  viewport_w: number;
  viewport_h: number;
  selector: string;
  element_text: string;
  status: CommentStatus;
  /** Local-only: true until Firestore has confirmed the comment. */
  pending?: boolean;
}

/** Everything captured when the tester ctrl+right-clicks a point in the app. */
export interface ComposerContext {
  x: number;
  y: number;
  page_x: number;
  page_y: number;
  viewport_w: number;
  viewport_h: number;
  selector: string;
  element_text: string;
  screen: string;
  tab_title: string;
  url: string;
}

export interface BuildCommentInput extends ComposerContext {
  text: string;
  user_code: string;
  user_name: string;
  id?: string;
  created_at?: string;
  status?: CommentStatus;
  pending?: boolean;
}

export interface ComposerState {
  context: ComposerContext;
}

export interface CommentsRemote {
  /** `null` when the comments cannot be read back: the device's own copy is then the list. */
  list(): Promise<CommentRecord[] | null>;
  /** Must be safe to repeat: the record keeps its own id. May never settle while offline. */
  add(record: CommentRecord): Promise<void>;
  update(id: string, patch: Partial<CommentRecord>): Promise<void>;
  remove(id: string): Promise<void>;
}

export const COMMENTS_KEY = 'storeline-proto:comments';

const ELEMENT_TEXT_LIMIT = 120;

export function newCommentId(): string {
  const c = globalThis.crypto;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  return `c-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e6).toString(36)}`;
}

/** Pure record builder so tests can pin the exact stored shape. */
export function buildCommentRecord(input: BuildCommentInput): CommentRecord {
  return {
    id: input.id ?? newCommentId(),
    text: input.text.trim(),
    created_at: input.created_at ?? new Date().toISOString(),
    user_code: input.user_code,
    user_name: input.user_name,
    screen: input.screen,
    tab_title: input.tab_title,
    url: input.url,
    x: input.x,
    y: input.y,
    page_x: input.page_x,
    page_y: input.page_y,
    viewport_w: input.viewport_w,
    viewport_h: input.viewport_h,
    selector: input.selector,
    element_text: input.element_text.replace(/\s+/g, ' ').trim().slice(0, ELEMENT_TEXT_LIMIT),
    status: input.status ?? 'OPEN',
    pending: input.pending ?? false,
  };
}

function byNewest(a: CommentRecord, b: CommentRecord): number {
  return b.created_at.localeCompare(a.created_at);
}

function isCommentRecord(value: unknown): value is CommentRecord {
  if (typeof value !== 'object' || value === null) return false;
  const o = value as Record<string, unknown>;
  return typeof o.id === 'string' && typeof o.text === 'string' && typeof o.created_at === 'string';
}

/** Read the device cache. Any damaged snapshot only costs the local comments. */
export function readLocalComments(): CommentRecord[] {
  try {
    const raw = localStorage.getItem(COMMENTS_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(isCommentRecord).sort(byNewest);
  } catch {
    return [];
  }
}

export function writeLocalComments(list: CommentRecord[]): void {
  try {
    localStorage.setItem(COMMENTS_KEY, JSON.stringify(list));
  } catch {
    // Quota or privacy mode: the in-memory list still works.
  }
}

export function upsertLocalComment(comment: CommentRecord): void {
  const list = readLocalComments().filter((c) => c.id !== comment.id);
  writeLocalComments([comment, ...list]);
}

export function removeLocalComment(id: string): void {
  writeLocalComments(readLocalComments().filter((c) => c.id !== id));
}

/**
 * The server list wins. A local comment missing from it is kept, unless it was already synced
 * before the list was requested: then it was deleted elsewhere.
 */
function mergeComments(
  remote: CommentRecord[],
  local: CommentRecord[],
  syncedBefore: Set<string>,
): CommentRecord[] {
  const seen = new Set(remote.map((c) => c.id));
  return [...remote, ...local.filter((c) => !seen.has(c.id) && !syncedBefore.has(c.id))].sort(
    byNewest,
  );
}

function textField(data: Record<string, unknown>, key: string, fallback = ''): string {
  const value = data[key];
  return typeof value === 'string' ? value : fallback;
}

function numField(data: Record<string, unknown>, key: string): number {
  const value = data[key];
  return typeof value === 'number' && Number.isFinite(value) ? value : 0;
}

function fromRemote(id: string, data: Record<string, unknown>): CommentRecord {
  return {
    id,
    text: textField(data, 'text'),
    created_at: textField(data, 'created_at', new Date().toISOString()),
    user_code: textField(data, 'user_code'),
    user_name: textField(data, 'user_name'),
    screen: textField(data, 'screen'),
    tab_title: textField(data, 'tab_title'),
    url: textField(data, 'url'),
    x: numField(data, 'x'),
    y: numField(data, 'y'),
    page_x: numField(data, 'page_x'),
    page_y: numField(data, 'page_y'),
    viewport_w: numField(data, 'viewport_w'),
    viewport_h: numField(data, 'viewport_h'),
    selector: textField(data, 'selector'),
    element_text: textField(data, 'element_text'),
    status: data.status === 'RESOLVED' ? 'RESOLVED' : 'OPEN',
    pending: false,
  };
}

function messageOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === 'string') return error;
  return t('comments.unknownError');
}

function querySelectorSafe(selector: string): HTMLElement | null {
  if (!selector) return null;
  try {
    const element = document.querySelector(selector);
    return element instanceof HTMLElement ? element : null;
  } catch {
    return null;
  }
}

const firebaseRemote: CommentsRemote = {
  async list(): Promise<CommentRecord[]> {
    const db = await getDb();
    const { collection, getDocsFromServer, orderBy, query } = await import('firebase/firestore');
    // Plain getDocs answers with an empty list while offline, which would wipe the device cache.
    const snapshot = await getDocsFromServer(
      query(collection(db, 'comments'), orderBy('created_at', 'desc')),
    );
    return snapshot.docs.map((entry) => fromRemote(entry.id, entry.data()));
  },

  async add(record: CommentRecord): Promise<void> {
    const db = await getDb();
    const { doc, setDoc } = await import('firebase/firestore');
    const payload: Record<string, unknown> = { ...record };
    delete payload.pending;
    // Written under the record's own id, so a retry cannot create a duplicate.
    await setDoc(doc(db, 'comments', record.id), payload);
  },

  async update(id: string, patch: Partial<CommentRecord>): Promise<void> {
    const db = await getDb();
    const { doc, updateDoc } = await import('firebase/firestore');
    const data: Record<string, unknown> = { ...patch };
    delete data.id;
    delete data.pending;
    await updateDoc(doc(db, 'comments', id), data);
  },

  async remove(id: string): Promise<void> {
    const db = await getDb();
    const { deleteDoc, doc } = await import('firebase/firestore');
    await deleteDoc(doc(db, 'comments', id));
  },
};

/** Written out in full so a shipped build folds it and drops the Firebase SDK. */
let remote: CommentsRemote =
  import.meta.env.VITE_PROTOTYPE !== 'false' ? firebaseRemote : shopRemote;

/** Test seam: replace the Firebase adapter so unit tests never reach the network. */
export function setCommentsRemote(next: CommentsRemote): void {
  remote = next;
}

/** Comment store for the feedback layer. */
class CommentStore {
  comments = $state<CommentRecord[]>([]);
  loading = $state(false);
  error = $state('');
  panelOpen = $state(false);
  composer = $state<ComposerState | null>(null);
  focusId = $state<string | null>(null);
  /** Ids with a write under way, so a refresh does not send them again. */
  readonly #sending = new Set<string>();

  async load(): Promise<void> {
    this.loading = true;
    const cached = readLocalComments();
    if (cached.length > 0) this.comments = cached;
    const syncedBefore = new Set(cached.filter((c) => !c.pending).map((c) => c.id));
    try {
      const remoteComments = await remote.list();
      this.comments = remoteComments
        ? mergeComments(remoteComments, readLocalComments(), syncedBefore)
        : readLocalComments();
      writeLocalComments(this.comments);
      this.error = '';
      for (const comment of this.comments) if (comment.pending) void this.#send(comment);
    } catch (e) {
      this.comments = readLocalComments();
      this.error = t('comments.loadFailed', { message: messageOf(e) });
    } finally {
      this.loading = false;
    }
  }

  async refresh(): Promise<void> {
    await this.load();
  }

  openPanel(): void {
    this.composer = null;
    this.panelOpen = true;
  }

  closePanel(): void {
    this.panelOpen = false;
  }

  startComposer(context: ComposerContext): void {
    this.panelOpen = false;
    this.composer = { context };
  }

  cancelComposer(): void {
    this.composer = null;
  }

  async add(text: string): Promise<void> {
    const context = this.composer?.context;
    const body = text.trim();
    if (!context || !body) return;

    const record = buildCommentRecord({
      ...context,
      text: body,
      user_code: session.user?.code ?? 'GUEST',
      user_name: session.user?.full_name ?? t('comments.guest'),
      pending: true,
    });
    // Keep it on this device first: a Firestore write never settles while the network is blocked.
    this.comments = [record, ...this.comments];
    upsertLocalComment(record);
    this.composer = null;
    await this.#send(record);
  }

  /** Write a pending comment to Firestore, then apply what the user did to it meanwhile. */
  async #send(record: CommentRecord): Promise<void> {
    if (this.#sending.has(record.id)) return;
    this.#sending.add(record.id);
    const sent: CommentRecord = { ...record };
    try {
      await remote.add(sent);
      const current = this.comments.find((c) => c.id === sent.id);
      if (!current) {
        await remote.remove(sent.id);
        return;
      }
      if (current.status !== sent.status) {
        await remote.update(sent.id, { status: current.status });
      }
      const saved: CommentRecord = { ...current, pending: false };
      this.comments = this.comments.map((c) => (c.id === saved.id ? saved : c));
      upsertLocalComment(saved);
      this.error = '';
    } catch (e) {
      this.error = t('comments.saveFailed', { message: messageOf(e) });
    } finally {
      this.#sending.delete(sent.id);
    }
  }

  async resolve(comment: CommentRecord): Promise<void> {
    const next: CommentRecord = {
      ...comment,
      status: comment.status === 'OPEN' ? 'RESOLVED' : 'OPEN',
    };
    this.comments = this.comments.map((c) => (c.id === comment.id ? next : c));
    upsertLocalComment(next);
    if (comment.pending) return;
    try {
      await remote.update(comment.id, { status: next.status });
    } catch (e) {
      this.error = t('comments.syncFailed', { message: messageOf(e) });
    }
  }

  async remove(comment: CommentRecord): Promise<void> {
    this.comments = this.comments.filter((c) => c.id !== comment.id);
    removeLocalComment(comment.id);
    if (comment.pending) return;
    try {
      await remote.remove(comment.id);
    } catch (e) {
      this.error = t('comments.syncFailed', { message: messageOf(e) });
    }
  }

  focusComment(comment: CommentRecord): void {
    this.focusId = comment.id;
    const target = querySelectorSafe(comment.selector);
    if (!target) return;
    target.scrollIntoView?.({ block: 'center', behavior: 'smooth' });
    target.classList.add('storeline-comment-focus');
    window.setTimeout(() => target.classList.remove('storeline-comment-focus'), 1600);
  }
}

export const comments = new CommentStore();
