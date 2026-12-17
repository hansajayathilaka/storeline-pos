// F22 master data import screen: the owner checks a package, then imports exactly what was checked;
// a blocked or invalid package cannot be imported; a user without masters.import sees only the note;
// a file of another type is refused before it is read; the server's refusal is shown.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import MastersImportScreen from './MastersImportScreen.svelte';
import { hasPermission } from '../../lib/session/permissions';

const { api, perms } = vi.hoisted(() => ({
  api: {
    masters: {
      preview: vi.fn(),
      apply: vi.fn(),
    },
  },
  perms: { granted: [] as string[] },
}));

vi.mock('../../lib/api/client', () => ({ api }));
vi.mock('../../lib/session/session.svelte', () => ({
  session: {
    can: (required?: string | readonly string[]) =>
      required === undefined ||
      (typeof required === 'string'
        ? hasPermission(perms.granted, required)
        : required.some((r) => hasPermission(perms.granted, r))),
  },
}));

const OWNER = ['masters.import'];
const PACKAGE = '{"format":"storeline-seed","version":1,"company":{"name":"Test Motors"}}';
const tab = (): never => ({ id: 't1', state: {} }) as never;

function preview(over: Record<string, unknown> = {}) {
  return {
    company_name: 'Test Motors',
    generated_from: 'synthetic',
    can_apply: true,
    blocked_reason: null,
    counts: [{ entity: 'items', file: 2, inserted: 2, updated: 0, unchanged: 0, rejected: 0 }],
    errors: [],
    issues: [],
    ...over,
  };
}

function applied() {
  return {
    company_name: 'Test Motors',
    source_name: 'masters.json',
    applied_at: '2026-12-18T04:30:00.000Z',
    counts: [{ entity: 'items', file: 2, inserted: 2, updated: 0, unchanged: 0, rejected: 0 }],
    issues: [],
  };
}

/** Choose a file through the file input, as the browser does. */
async function choose(name: string, content = PACKAGE): Promise<void> {
  const input = document.getElementById('masters-file') as HTMLInputElement;
  const file = new File([content], name, { type: 'application/json' });
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  await fireEvent.change(input);
  await waitFor(() => expect(screen.getByText(`Chosen: ${name}`)).toBeInTheDocument());
}

const checkButton = () => screen.getByRole('button', { name: 'Check file' });
const importButton = () => screen.getByRole('button', { name: 'Import into this database' });

beforeEach(() => {
  api.masters.preview.mockReset();
  api.masters.apply.mockReset();
  perms.granted = OWNER;
});

describe('F22 master data import screen', () => {
  it('checks the chosen package, then imports exactly the checked text with a new request id', async () => {
    api.masters.preview.mockResolvedValue(preview());
    api.masters.apply.mockResolvedValue(applied());
    render(MastersImportScreen, { tab: tab() });

    expect(checkButton()).toBeDisabled();
    expect(importButton()).toBeDisabled();
    await choose('buddhika-masters.json');
    expect(checkButton()).toBeEnabled();
    expect(importButton()).toBeDisabled();

    await fireEvent.click(checkButton());
    await waitFor(() =>
      expect(api.masters.preview).toHaveBeenCalledWith({
        content: PACKAGE,
        file_name: 'buddhika-masters.json',
      }),
    );
    expect(await screen.findByText('What the import will do')).toBeInTheDocument();
    expect(screen.getByText(/Checked for Test Motors\./)).toBeInTheDocument();
    const row = document.querySelector('tr[data-entity="items"]');
    expect(row?.textContent).toContain('Items');

    await waitFor(() => expect(importButton()).toBeEnabled());
    await fireEvent.click(importButton());
    await waitFor(() => expect(api.masters.apply).toHaveBeenCalledTimes(1));
    const req = api.masters.apply.mock.calls[0]?.[0];
    expect(req.content).toBe(PACKAGE);
    expect(req.file_name).toBe('buddhika-masters.json');
    expect(req.client_request_id).toMatch(/^masters-/);
    expect(await screen.findByText(/imported from masters\.json/)).toBeInTheDocument();
    expect(screen.getByText('What was imported')).toBeInTheDocument();
  });

  it('a blocked package (posted documents) shows the reason and cannot be imported', async () => {
    api.masters.preview.mockResolvedValue(
      preview({
        can_apply: false,
        blocked_reason: 'This database already holds posted documents or stock movements.',
        counts: [],
      }),
    );
    render(MastersImportScreen, { tab: tab() });
    await choose('masters.json');
    await fireEvent.click(checkButton());
    expect(await screen.findByText(/already holds posted documents/)).toBeInTheDocument();
    expect(importButton()).toBeDisabled();
    expect(api.masters.apply).not.toHaveBeenCalled();
  });

  it('a package the seed rules refuse lists the problems and cannot be imported', async () => {
    api.masters.preview.mockResolvedValue(
      preview({ can_apply: false, errors: ['item ITM001: unknown category `NOPE`'], counts: [] }),
    );
    render(MastersImportScreen, { tab: tab() });
    await choose('masters.json');
    await fireEvent.click(checkButton());
    expect(
      await screen.findByText(
        'This file cannot be imported. Fix the problems below and choose the file again.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByText('item ITM001: unknown category `NOPE`')).toBeInTheDocument();
    expect(importButton()).toBeDisabled();
  });

  it('a user without masters.import sees the owner note and cannot choose a file', async () => {
    perms.granted = ['sales.invoice.create'];
    render(MastersImportScreen, { tab: tab() });
    expect(screen.getByText('Only the owner can import master data.')).toBeInTheDocument();
    expect(document.getElementById('masters-file')).toBeDisabled();
    expect(checkButton()).toBeDisabled();
  });

  it('a file of another type is refused before it is read or sent', async () => {
    render(MastersImportScreen, { tab: tab() });
    const input = document.getElementById('masters-file') as HTMLInputElement;
    Object.defineProperty(input, 'files', {
      value: [new File(['a,b'], 'items.csv', { type: 'text/csv' })],
      configurable: true,
    });
    await fireEvent.change(input);
    expect(await screen.findByText('Choose a .json or .slmasters file.')).toBeInTheDocument();
    expect(checkButton()).toBeDisabled();
    expect(api.masters.preview).not.toHaveBeenCalled();
  });

  it('a refused import shows the server message and nothing is reported as imported', async () => {
    api.masters.preview.mockResolvedValue(preview());
    api.masters.apply.mockRejectedValue(
      Object.assign(new Error('This database already holds posted documents or stock movements.'), {
        code: 'CONFLICT',
      }),
    );
    render(MastersImportScreen, { tab: tab() });
    await choose('masters.json');
    await fireEvent.click(checkButton());
    await waitFor(() => expect(importButton()).toBeEnabled());
    await fireEvent.click(importButton());
    expect(await screen.findByText(/already holds posted documents/)).toBeInTheDocument();
    expect(screen.queryByText(/imported from/)).toBeNull();
  });
});
