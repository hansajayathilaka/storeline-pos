// F22 master data import screen: the owner checks a package, then imports exactly what was checked;
// a blocked or invalid package cannot be imported; a user without masters.import sees only the note;
// a file of another type is refused before it is read; the server's refusal is shown.
// CSV files: problems are listed and nothing is sent; clean files go to the same check and import.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import MastersImportScreen from './MastersImportScreen.svelte';
import { hasPermission } from '../../lib/session/permissions';
import { keys } from '../../lib/keyboard/manager.svelte';
import { ui } from '../../lib/shell/ui.svelte';

const { api, perms } = vi.hoisted(() => ({
  api: {
    masters: {
      preview: vi.fn(),
      apply: vi.fn(),
    },
    admin: { company: vi.fn() },
    refdata: { entries: vi.fn() },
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
  api.admin.company.mockReset().mockResolvedValue({ business_name: 'Test Motors' });
  api.refdata.entries
    .mockReset()
    .mockImplementation(({ kind }: { kind: string }) =>
      Promise.resolve(
        kind === 'UNIT'
          ? [{ kind, id: 0, code: 'PCS', name: 'Pieces', allows_decimal: false, is_active: true }]
          : [],
      ),
    );
  perms.granted = OWNER;
});

describe('F22 master data import screen', () => {
  it('checks the chosen package, then imports exactly the checked text with a new request id', async () => {
    api.masters.preview.mockResolvedValue(preview());
    api.masters.apply.mockResolvedValue(applied());
    render(MastersImportScreen, { tab: tab() });

    expect(checkButton()).toBeDisabled();
    expect(importButton()).toBeDisabled();
    await choose('shop-masters.json');
    expect(checkButton()).toBeEnabled();
    expect(importButton()).toBeDisabled();

    await fireEvent.click(checkButton());
    await waitFor(() =>
      expect(api.masters.preview).toHaveBeenCalledWith({
        content: PACKAGE,
        file_name: 'shop-masters.json',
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
    expect(req.file_name).toBe('shop-masters.json');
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
      value: [new File(['a,b'], 'items.xlsx')],
      configurable: true,
    });
    await fireEvent.change(input);
    expect(await screen.findByText(/^Choose \.csv files, or one/)).toBeInTheDocument();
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

const ITEMS_CSV =
  'Code,Description,Category,Unit,Selling price\r\nA1,Brake pad,Brakes,PCS,"1,250.50"\r\n';

/** Choose spreadsheets through the file input. */
async function chooseCsv(...files: [name: string, content: string][]): Promise<void> {
  const input = document.getElementById('masters-file') as HTMLInputElement;
  Object.defineProperty(input, 'files', {
    value: files.map(([name, content]) => new File([content], name, { type: 'text/csv' })),
    configurable: true,
  });
  await fireEvent.change(input);
}

describe('F22 import from spreadsheets', () => {
  it('lists every problem with file, row and column, and sends nothing', async () => {
    render(MastersImportScreen, { tab: tab() });
    await chooseCsv([
      'items.csv',
      'Code,Description,Category,Unit,Selling price\nA1,Brake pad,Brakes,PCS,12.345\nA1,Lever,Brakes,PCS,5',
    ]);
    expect(await screen.findByLabelText('items.csv')).toHaveValue('items');
    await fireEvent.click(checkButton());
    expect(await screen.findByText('Problems in the files (2)')).toBeInTheDocument();
    const cells = [...document.querySelectorAll('.csv-errors tbody tr')].map((tr) =>
      [...tr.querySelectorAll('td')].map((td) => td.textContent),
    );
    expect(cells).toEqual([
      ['items.csv', '2', 'Selling price', '"12.345" has more than 2 decimals.'],
      ['items.csv', '3', 'Code', 'Code A1 is already used in items.csv, row 2.'],
    ]);
    expect(api.masters.preview).not.toHaveBeenCalled();
    expect(importButton()).toBeDisabled();
  });

  it('sends clean files as one package to the check, then imports the same text', async () => {
    api.masters.preview.mockResolvedValue(preview());
    api.masters.apply.mockResolvedValue(applied());
    render(MastersImportScreen, { tab: tab() });
    await chooseCsv(
      ['items.csv', ITEMS_CSV],
      ['customers.csv', 'Code,Name,Credit limit\nC1,Test Customer,500'],
    );
    await waitFor(() => expect(checkButton()).toBeEnabled());
    await fireEvent.click(checkButton());
    await waitFor(() => expect(api.masters.preview).toHaveBeenCalledTimes(1));
    const sent = api.masters.preview.mock.calls[0]?.[0];
    expect(sent.file_name).toBe('items.csv + customers.csv');
    const pkg = JSON.parse(sent.content);
    expect(pkg.company.name).toBe('Test Motors');
    expect(pkg.items[0]).toMatchObject({ code: 'A1', selling_price: 125_050 });
    expect(pkg.customers[0]).toMatchObject({ code: 'C1', credit_limit: 50_000 });

    await waitFor(() => expect(importButton()).toBeEnabled());
    await fireEvent.click(importButton());
    await waitFor(() => expect(api.masters.apply).toHaveBeenCalledTimes(1));
    expect(api.masters.apply.mock.calls[0]?.[0].content).toBe(sent.content);
  });

  it('asks what a file holds when its headings fit more than one kind', async () => {
    api.masters.preview.mockResolvedValue(preview());
    render(MastersImportScreen, { tab: tab() });
    await chooseCsv(['people.csv', 'Code,Name,Mobile\nS1,Test Supplier,077 555 0100']);
    const kind = await screen.findByLabelText('people.csv');
    expect(kind).toHaveValue('');
    expect(checkButton()).toBeDisabled();
    await fireEvent.change(kind, { target: { value: 'suppliers' } });
    await waitFor(() => expect(checkButton()).toBeEnabled());
    await fireEvent.click(checkButton());
    await waitFor(() => expect(api.masters.preview).toHaveBeenCalled());
    const pkg = JSON.parse(api.masters.preview.mock.calls[0]?.[0].content);
    expect(pkg.suppliers).toHaveLength(1);
    expect(pkg.customers).toEqual([]);
  });

  it('asks before existing records are replaced; No keeps them', async () => {
    api.masters.preview.mockResolvedValue(
      preview({
        counts: [{ entity: 'items', file: 1, inserted: 0, updated: 1, unchanged: 0, rejected: 0 }],
      }),
    );
    render(MastersImportScreen, { tab: tab() });
    await chooseCsv(['items.csv', ITEMS_CSV]);
    await waitFor(() => expect(checkButton()).toBeEnabled());
    await fireEvent.click(checkButton());
    await waitFor(() => expect(importButton()).toBeEnabled());
    await fireEvent.click(importButton());
    await waitFor(() => expect(ui.confirmRequest).not.toBeNull());
    ui.confirmRequest?.resolve(false);
    await waitFor(() => expect(ui.confirmRequest).toBeNull());
    expect(api.masters.apply).not.toHaveBeenCalled();
  });

  it('refuses CSV and JSON files chosen together, and a broken CSV', async () => {
    render(MastersImportScreen, { tab: tab() });
    await chooseCsv(['items.csv', ITEMS_CSV], ['masters.json', PACKAGE]);
    expect(await screen.findByText(/not both together/)).toBeInTheDocument();
    await chooseCsv(['items.csv', 'Code,Name\nA1,"open']);
    expect(await screen.findByText(/items\.csv, row 2: a quote/)).toBeInTheDocument();
    expect(checkButton()).toBeDisabled();
  });

  it('works by keyboard: Alt+O opens the file choice, Alt+C checks, F5 imports, a held key does not', async () => {
    api.masters.preview.mockResolvedValue(preview());
    api.masters.apply.mockResolvedValue(applied());
    const detach = keys.attach(window);
    try {
      render(MastersImportScreen, { tab: tab() });
      const input = document.getElementById('masters-file') as HTMLInputElement;
      const opened = vi.spyOn(input, 'click').mockImplementation(() => undefined);
      await fireEvent.keyDown(window, { key: 'o', code: 'KeyO', altKey: true });
      expect(opened).toHaveBeenCalledTimes(1);

      await chooseCsv(['items.csv', ITEMS_CSV]);
      await waitFor(() => expect(checkButton()).toBeEnabled());
      await fireEvent.keyDown(window, { key: 'F5', code: 'F5' });
      expect(api.masters.apply).not.toHaveBeenCalled();
      await fireEvent.keyDown(window, { key: 'c', code: 'KeyC', altKey: true });
      await waitFor(() => expect(importButton()).toBeEnabled());
      await fireEvent.keyDown(window, { key: 'F5', code: 'F5', repeat: true });
      expect(api.masters.apply).not.toHaveBeenCalled();
      await fireEvent.keyDown(window, { key: 'F5', code: 'F5' });
      await waitFor(() => expect(api.masters.apply).toHaveBeenCalledTimes(1));
      expect(keys.legend().map((l) => l.label)).toContain('masters.keys.import');
    } finally {
      detach();
    }
  });

  it('saves a template for each kind', async () => {
    const saved: string[] = [];
    const createUrl = vi.fn(() => 'blob:test');
    vi.stubGlobal(
      'URL',
      Object.assign(URL, { createObjectURL: createUrl, revokeObjectURL: vi.fn() }),
    );
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      saved.push(this.download);
    });
    render(MastersImportScreen, { tab: tab() });
    for (const kind of ['Items', 'Customers', 'Suppliers']) {
      await fireEvent.click(screen.getByRole('button', { name: `Save template: ${kind}` }));
    }
    expect(saved).toEqual([
      'storeline-items-template.csv',
      'storeline-customers-template.csv',
      'storeline-suppliers-template.csv',
    ]);
    click.mockRestore();
    vi.unstubAllGlobals();
  });
});
