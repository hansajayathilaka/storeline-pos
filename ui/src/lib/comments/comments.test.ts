import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import CommentLayer from './CommentLayer.svelte';
import {
  COMMENTS_KEY,
  buildCommentRecord,
  comments,
  readLocalComments,
  setCommentsRemote,
  writeLocalComments,
  type BuildCommentInput,
  type CommentRecord,
  type CommentsRemote,
  type ComposerContext,
} from './comments.svelte';

function input(overrides: Partial<BuildCommentInput> = {}): BuildCommentInput {
  return {
    text: 'Note',
    user_code: 'CASH',
    user_name: 'Kasun Perera',
    screen: 'sales.invoice',
    tab_title: 'Invoice · NEW',
    url: 'http://localhost:5173/',
    x: 120,
    y: 240,
    page_x: 120,
    page_y: 240,
    viewport_w: 1366,
    viewport_h: 768,
    selector: '#screen-area',
    element_text: 'Save',
    ...overrides,
  };
}

function context(overrides: Partial<ComposerContext> = {}): ComposerContext {
  const base = input();
  return {
    x: base.x,
    y: base.y,
    page_x: base.page_x,
    page_y: base.page_y,
    viewport_w: base.viewport_w,
    viewport_h: base.viewport_h,
    selector: base.selector,
    element_text: base.element_text,
    screen: base.screen,
    tab_title: base.tab_title,
    url: base.url,
    ...overrides,
  };
}

const FIREBASE_DENIED = 'Firebase 403: Missing or insufficient permissions';

function offlineRemote(): CommentsRemote {
  const fail = async (): Promise<never> => {
    throw new Error(FIREBASE_DENIED);
  };
  return {
    list: fail,
    add: fail,
    update: fail,
    remove: fail,
  };
}

describe('comment record builder', () => {
  it('builds the full record and trims/caps the captured element text', () => {
    const record = buildCommentRecord(
      input({
        id: 'fixed-id',
        created_at: '2026-12-14T00:00:00.000Z',
        text: '  Brake shoe price looks wrong  ',
        element_text: `  Brake   shoe  ${'x'.repeat(200)}`,
      }),
    );

    expect(record).toMatchObject({
      id: 'fixed-id',
      created_at: '2026-12-14T00:00:00.000Z',
      user_code: 'CASH',
      user_name: 'Kasun Perera',
      screen: 'sales.invoice',
      tab_title: 'Invoice · NEW',
      url: 'http://localhost:5173/',
      x: 120,
      y: 240,
      page_x: 120,
      page_y: 240,
      viewport_w: 1366,
      viewport_h: 768,
      selector: '#screen-area',
      status: 'OPEN',
      pending: false,
    });
    expect(record.text).toBe('Brake shoe price looks wrong');
    expect(record.element_text).toHaveLength(120);
    expect(record.element_text.startsWith('Brake shoe x')).toBe(true);
  });
});

describe('localStorage fallback', () => {
  beforeEach(() => {
    localStorage.clear();
    setCommentsRemote(offlineRemote());
    comments.comments = [];
    comments.composer = null;
    comments.panelOpen = false;
    comments.error = '';
    comments.loading = false;
  });

  it('stores a pending comment locally when Firestore rejects the write', async () => {
    comments.startComposer(context());
    await comments.add('  Brake shoe price is wrong  ');

    expect(comments.comments).toHaveLength(1);
    const saved = comments.comments[0];
    expect(saved?.text).toBe('Brake shoe price is wrong');
    expect(saved?.pending).toBe(true);
    expect(comments.error).toContain('403');

    const stored = readLocalComments();
    expect(stored).toHaveLength(1);
    expect(stored[0]?.text).toBe('Brake shoe price is wrong');
    expect(stored[0]?.pending).toBe(true);
    expect(localStorage.getItem(COMMENTS_KEY)).toContain('Brake shoe price is wrong');
  });

  it('loads local comments and reports the Firebase error when getDocs fails', async () => {
    writeLocalComments([
      buildCommentRecord(input({ id: 'local-1', text: 'Saved offline', pending: true })),
    ]);

    await comments.load();

    expect(comments.comments.map((c) => c.id)).toEqual(['local-1']);
    expect(comments.error).toContain('403');
    expect(comments.loading).toBe(false);
  });

  it('merges pending local comments into a successful Firestore list', async () => {
    const localPending = buildCommentRecord(
      input({
        id: 'local-1',
        text: 'Offline note',
        pending: true,
        created_at: '2026-12-14T02:00:00.000Z',
      }),
    );
    const remoteComment = buildCommentRecord(
      input({ id: 'remote-1', text: 'Synced note', created_at: '2026-12-14T01:00:00.000Z' }),
    );
    writeLocalComments([localPending]);
    setCommentsRemote({
      list: async () => [remoteComment],
      add: async () => undefined,
      update: async () => undefined,
      remove: async () => undefined,
    });

    await comments.load();

    expect(comments.comments.map((c) => c.id)).toEqual(['local-1', 'remote-1']);
    expect(comments.error).toBe('');
  });

  it('keeps a comment on the device while the Firestore write never settles', async () => {
    setCommentsRemote({ ...offlineRemote(), add: () => new Promise<void>(() => undefined) });
    comments.startComposer(context());
    void comments.add('Written while blocked');

    expect(readLocalComments()).toMatchObject([{ text: 'Written while blocked', pending: true }]);

    await comments.load();
    expect(comments.comments.map((c) => c.text)).toEqual(['Written while blocked']);
  });

  it('sends pending comments again, under the same id, once Firestore answers', async () => {
    writeLocalComments([buildCommentRecord(input({ id: 'local-3', pending: true }))]);
    const sent: string[] = [];
    setCommentsRemote({
      ...offlineRemote(),
      list: async () => [],
      add: async (record) => {
        sent.push(record.id);
      },
    });

    await comments.load();

    await waitFor(() => expect(readLocalComments()[0]?.pending).toBe(false));
    expect(sent).toEqual(['local-3']);
    expect(comments.comments.map((c) => c.id)).toEqual(['local-3']);
  });

  it('keeps a comment that was synced while an older list was still loading', async () => {
    let answer: (list: CommentRecord[]) => void = () => undefined;
    setCommentsRemote({
      ...offlineRemote(),
      list: () => new Promise<CommentRecord[]>((resolve) => (answer = resolve)),
      add: async () => undefined,
    });
    const loading = comments.load();
    comments.startComposer(context());
    await comments.add('Added during load');
    answer([]);
    await loading;

    expect(comments.comments.map((c) => c.text)).toEqual(['Added during load']);
    expect(readLocalComments()).toHaveLength(1);
  });

  it('drops a synced comment that was deleted elsewhere', async () => {
    writeLocalComments([buildCommentRecord(input({ id: 'gone' }))]);
    setCommentsRemote({ ...offlineRemote(), list: async () => [] });

    await comments.load();

    expect(comments.comments).toHaveLength(0);
    expect(readLocalComments()).toHaveLength(0);
  });

  it('deletes the remote copy when the comment was removed during the write', async () => {
    let finish: () => void = () => undefined;
    const removed: string[] = [];
    setCommentsRemote({
      ...offlineRemote(),
      add: () => new Promise<void>((resolve) => (finish = resolve)),
      remove: async (id) => {
        removed.push(id);
      },
    });
    comments.startComposer(context());
    const adding = comments.add('Changed my mind');
    const record = comments.comments[0]!;
    await comments.remove(record);
    finish();
    await adding;

    expect(removed).toEqual([record.id]);
    expect(comments.comments).toHaveLength(0);
  });

  it('resolve and remove update the local copy even when Firestore is down', async () => {
    const record = buildCommentRecord(input({ id: 'local-2', pending: true }));
    comments.comments = [record];

    await comments.resolve(record);
    expect(comments.comments[0]?.status).toBe('RESOLVED');
    expect(readLocalComments()[0]?.status).toBe('RESOLVED');

    await comments.remove(record);
    expect(comments.comments).toHaveLength(0);
    expect(readLocalComments()).toHaveLength(0);
  });
});

describe('comment layer', () => {
  beforeEach(() => {
    localStorage.clear();
    setCommentsRemote(offlineRemote());
    comments.comments = [];
    comments.composer = null;
    comments.panelOpen = false;
    comments.error = '';
    comments.loading = false;
  });

  it('opens the composer with Ctrl + right-click on the login screen and saves locally', async () => {
    render(CommentLayer);

    await fireEvent.contextMenu(document.body, {
      ctrlKey: true,
      clientX: 120,
      clientY: 80,
      pageX: 120,
      pageY: 80,
    });

    const dialog = await screen.findByRole('dialog', { name: 'Add comment' });
    expect(dialog).toHaveTextContent('login');

    const box = within(dialog).getByRole('textbox');
    await fireEvent.input(box, { target: { value: 'Login screen feedback' } });
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Save comment' }));

    await waitFor(() => expect(readLocalComments()).toHaveLength(1));
    expect(readLocalComments()[0]?.screen).toBe('login');
    expect(readLocalComments()[0]?.pending).toBe(true);
  });
});
