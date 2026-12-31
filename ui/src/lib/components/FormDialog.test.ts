// FormDialog: the form behind the supplier, payment, role, account and printer dialogs. A mistake here
// reaches every money-posting form, so the tests check what is sent and what is held back.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiFault } from '../api/transport';
import type { FieldError, Session, Warning } from '../api/types';
import { keys } from '../keyboard/manager.svelte';
import { session } from '../session/session.svelte';
import FormDialog from './FormDialog.svelte';
import type { FormField, FormSubmit, FormValues } from './form';

const FIELDS: FormField[] = [
  { name: 'name', label: 'Name', type: 'text', required: true },
  { name: 'amount', label: 'Amount', type: 'money', required: true },
  { name: 'note', label: 'Note', type: 'text' },
];
const FILLED: FormValues = { name: 'Rent', amount: 125_050 };

const warning = (key: string): Warning => ({
  code: key,
  key,
  message: `Check ${key}`,
  details: {},
});
const refusedFor = (...found: Warning[]) =>
  new ApiFault({
    code: 'VALIDATION',
    message: 'Please acknowledge the warnings',
    details: { warnings: found },
  });
const invalid = (...errors: Partial<FieldError>[]) =>
  new ApiFault({ code: 'VALIDATION', message: 'Not saved', details: { errors } });

type Submit = (form: FormSubmit) => Promise<void>;

function open(submit: Submit, fields: FormField[] = FIELDS, initial: FormValues = FILLED) {
  const onsubmit = vi.fn(submit);
  const onclose = vi.fn();
  render(FormDialog, { title: 'Test form', fields, initial, onsubmit, onclose });
  return { user: userEvent.setup(), onsubmit, onclose };
}

const sent = (fn: ReturnType<typeof open>['onsubmit'], call = 0): FormSubmit =>
  fn.mock.calls[call]![0];

describe('FormDialog', () => {
  let detach: () => void;
  beforeAll(() => {
    detach = keys.attach(window);
    session.current = { business_date: '2026-12-15', permissions: [] } as unknown as Session;
  });
  afterAll(() => {
    detach();
    session.current = null;
  });
  let ok: Submit;
  beforeEach(() => (ok = () => Promise.resolve()));

  it('focuses the first field and F5 sends typed money as integer cents', async () => {
    const { user, onsubmit } = open(ok, FIELDS, {});
    expect(screen.getByLabelText('Name')).toHaveFocus();
    await user.keyboard('Rent{Enter}1250.50{F5}');

    await waitFor(() => expect(onsubmit).toHaveBeenCalledOnce());
    expect(sent(onsubmit)).toMatchObject({
      values: { name: 'Rent', amount: 125_050, note: '' },
      acknowledged: [],
    });
    expect(sent(onsubmit).requestId).not.toBe('');
  });

  it('a missing required field sends nothing, says so at the field and takes the focus', async () => {
    const { user, onsubmit } = open(ok, FIELDS, { amount: 100, name: '   ' });
    await user.keyboard('{F5}');

    expect(await screen.findByRole('alert')).toHaveTextContent('Name is required.');
    await waitFor(() => expect(screen.getByLabelText('Name')).toHaveFocus());
    expect(onsubmit).not.toHaveBeenCalled();
  });

  it('a zero amount counts as missing', async () => {
    const { user, onsubmit } = open(ok, FIELDS, { name: 'Rent', amount: 0 });
    await user.keyboard('{F5}');

    expect(await screen.findByText('Amount is required.')).toBeInTheDocument();
    expect(onsubmit).not.toHaveBeenCalled();
  });

  it('a required field that is not shown does not block the save', async () => {
    const hidden: FormField = {
      name: 'cheque',
      label: 'Cheque',
      type: 'text',
      required: true,
      when: (v) => v.name === 'Cheque',
    };
    const { user, onsubmit } = open(ok, [...FIELDS, hidden]);
    expect(screen.queryByLabelText('Cheque')).toBeNull();
    await user.keyboard('{F5}');

    await waitFor(() => expect(onsubmit).toHaveBeenCalledOnce());
  });

  it('shows a backend field error at its field, once, and clears it on the next try', async () => {
    let refuse = true;
    const { user, onsubmit } = open(() =>
      refuse
        ? Promise.reject(invalid({ field: 'note', code: 'LENGTH', message: 'Note is too long' }))
        : Promise.resolve(),
    );
    await user.keyboard('{F5}');

    const field = (await screen.findByText('Note is too long')).closest('[data-field]');
    expect(field).toHaveAttribute('data-field', 'note');
    expect(screen.queryByText('Not saved')).toBeNull();
    await waitFor(() => expect(screen.getByLabelText('Note')).toHaveFocus());

    refuse = false;
    await user.keyboard('{F5}');
    await waitFor(() => expect(onsubmit).toHaveBeenCalledTimes(2));
    expect(screen.queryByText('Note is too long')).toBeNull();
  });

  it('an error of a field the form does not have is still shown', async () => {
    const { user } = open(() =>
      Promise.reject(invalid({ field: 'supplier_id', code: 'X', message: 'Supplier is inactive' })),
    );
    await user.keyboard('{F5}');

    const panel = await screen.findByRole('alert');
    expect(panel).toHaveTextContent('Not saved');
    expect(panel).toHaveTextContent('Supplier is inactive');
  });

  it('a failure that is not a backend error keeps the form open with a message', async () => {
    const { user, onclose } = open(() => Promise.reject(new Error('socket')));
    await user.keyboard('{F5}');

    expect(await screen.findByRole('alert')).toHaveTextContent('That could not be saved');
    expect(screen.getByLabelText('Name')).toHaveValue('Rent');
    expect(onclose).not.toHaveBeenCalled();
  });

  it('Ctrl+Enter accepts the shown warnings and sends the same request id', async () => {
    const { user, onsubmit } = open(({ acknowledged }) =>
      acknowledged.length === 2
        ? Promise.resolve()
        : Promise.reject(refusedFor(warning('a'), warning('b'))),
    );
    await user.keyboard('{F5}');
    expect(await screen.findByText('Check a')).toBeInTheDocument();
    expect(sent(onsubmit).acknowledged).toEqual([]);

    await user.keyboard('{Control>}{Enter}{/Control}');
    await waitFor(() => expect(onsubmit).toHaveBeenCalledTimes(2));
    expect(sent(onsubmit, 1).acknowledged).toEqual(['a', 'b']);
    expect(sent(onsubmit, 1).requestId).toBe(sent(onsubmit).requestId);
    expect(sent(onsubmit, 1).values).toEqual(sent(onsubmit).values);
  });

  it('Ctrl+Enter does nothing while there is no warning', async () => {
    const { user, onsubmit } = open(ok);
    await user.keyboard('{Control>}{Enter}{/Control}');
    expect(onsubmit).not.toHaveBeenCalled();
  });

  it('F5 again does not accept the warnings by itself', async () => {
    const { user, onsubmit } = open(() => Promise.reject(refusedFor(warning('a'))));
    await user.keyboard('{F5}');
    await screen.findByText('Check a');
    await user.keyboard('{F5}');

    await waitFor(() => expect(onsubmit).toHaveBeenCalledTimes(2));
    expect(sent(onsubmit, 1).acknowledged).toEqual([]);
  });

  it('a changed form drops the warnings, so an old answer is not used for a new amount', async () => {
    const { user, onsubmit } = open(() => Promise.reject(refusedFor(warning('a'))));
    await user.keyboard('{F5}');
    await screen.findByText('Check a');

    const amount = screen.getByLabelText('Amount');
    await user.clear(amount);
    await user.type(amount, '9999');
    expect(screen.queryByText('Check a')).toBeNull();
    await user.click(screen.getByLabelText('Note'));
    await user.keyboard('{Control>}{Enter}{/Control}');
    expect(onsubmit).toHaveBeenCalledOnce();
  });

  it('a second F5 or click while the first is on its way sends nothing more', async () => {
    let finish: () => void = () => undefined;
    const { user, onsubmit } = open(() => new Promise<void>((done) => (finish = done)));
    await user.keyboard('{F5}{F5}');
    const save = within(screen.getByRole('dialog')).getByRole('button', { name: /F5/ });
    expect(save).toBeDisabled();
    await user.click(save);
    expect(onsubmit).toHaveBeenCalledOnce();

    finish();
    await waitFor(() => expect(save).toBeEnabled());
  });

  it('Esc closes without sending', async () => {
    const { user, onsubmit, onclose } = open(ok);
    await user.keyboard('{Escape}');
    expect(onclose).toHaveBeenCalledOnce();
    expect(onsubmit).not.toHaveBeenCalled();
  });

  it('Enter walks the fields and ends on the save button', async () => {
    const { user, onsubmit } = open(ok);
    await user.keyboard('{Enter}');
    expect(screen.getByLabelText('Amount')).toHaveFocus();
    await user.keyboard('{Enter}');
    expect(screen.getByLabelText('Note')).toHaveFocus();
    await user.keyboard('{Enter}');
    expect(screen.getByRole('button', { name: /F5/ })).toHaveFocus();
    expect(onsubmit).not.toHaveBeenCalled();
  });

  it('a date typed but not left yet is read before the form is sent', async () => {
    const date: FormField = { name: 'date', label: 'Date', type: 'date', required: true };
    const { user, onsubmit } = open(ok, [date], { date: '2026-12-15' });
    const box = screen.getByLabelText('Date');
    await user.clear(box);
    await user.type(box, '10-12-2026{F5}');

    await waitFor(() => expect(onsubmit).toHaveBeenCalledOnce());
    expect(sent(onsubmit).values.date).toBe('2026-12-10');
  });

  it('F5 with an unreadable date must not post the old date', async () => {
    const date: FormField = { name: 'date', label: 'Date', type: 'date', required: true };
    const { user, onsubmit } = open(ok, [date], { date: '2026-12-15' });
    const box = screen.getByLabelText('Date');
    await user.clear(box);
    await user.type(box, '16-12-2026{F5}');

    await new Promise((done) => setTimeout(done, 20));
    expect(onsubmit).not.toHaveBeenCalled();
  });

  it('F5 with an unreadable amount must not post the last amount that could be read', async () => {
    const { user, onsubmit } = open(ok);
    const amount = screen.getByLabelText('Amount');
    await user.clear(amount);
    await user.type(amount, '12x50{F5}');

    await new Promise((done) => setTimeout(done, 20));
    expect(onsubmit).not.toHaveBeenCalled();
  });

  it('F5 with a cleared amount stops at the field until an amount is given', async () => {
    const { user, onsubmit } = open(ok);
    const amount = screen.getByLabelText('Amount');
    await user.clear(amount);
    await user.keyboard('{F5}');

    expect(await screen.findByRole('alert')).toHaveTextContent('Enter a value');
    expect(amount).toHaveFocus();
    expect(amount).toHaveValue('');
    expect(onsubmit).not.toHaveBeenCalled();

    await user.type(amount, '75{F5}');
    await waitFor(() => expect(onsubmit).toHaveBeenCalledOnce());
    expect(sent(onsubmit).values.amount).toBe(7_500);
  });

  it('text that cannot be read stops the Save button too, after the field was left', async () => {
    const { user, onsubmit } = open(ok);
    const amount = screen.getByLabelText('Amount');
    await user.clear(amount);
    await user.type(amount, '12x50');
    await user.click(screen.getByRole('button', { name: /F5/ }));

    expect(onsubmit).not.toHaveBeenCalled();
    expect(amount).toHaveValue('12x50');
    expect(amount).toHaveFocus();
    expect(screen.getByRole('alert')).toHaveTextContent('Check the number');
  });

  it('an optional date can be cleared', async () => {
    const due: FormField = { name: 'due', label: 'Due', type: 'date' };
    const { user, onsubmit } = open(ok, [due], { due: '2026-12-15' });
    await user.clear(screen.getByLabelText('Due'));
    await user.keyboard('{F5}');
    await waitFor(() => expect(onsubmit).toHaveBeenCalledOnce());
    expect(sent(onsubmit).values.due).toBe('');
  });

  it('Enter on an empty optional date must go to the next field', async () => {
    const fields: FormField[] = [
      { name: 'due', label: 'Due', type: 'date' },
      { name: 'note', label: 'Note', type: 'text' },
    ];
    const { user } = open(ok, fields, {});
    screen.getByLabelText('Due').focus();
    await user.keyboard('{Enter}');
    expect(screen.getByLabelText('Note')).toHaveFocus();
  });
});
