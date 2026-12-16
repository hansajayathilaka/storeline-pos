import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api/client';
import CustomerNoteDialog from './CustomerNoteDialog.svelte';
import WriteOffDialog from './WriteOffDialog.svelte';

const accounts = [
  {
    id: 5200,
    code: '5200',
    name: 'Discount allowed',
    type: 'EXPENSE',
    sub_type: '',
    parent_id: null,
    is_control: false,
    control_kind: null,
    is_cash: false,
    is_bank: false,
    allow_manual: true,
    is_active: true,
    has_postings: false,
    row_version: 1,
  },
];

afterEach(() => {
  vi.restoreAllMocks();
});

describe('WriteOffDialog (F10-FR-031)', () => {
  it('will not preview without a threshold, and Post stays off until a preview shows rows', async () => {
    const writeOff = vi.spyOn(api.ar, 'writeOff');
    render(WriteOffDialog, { onclose: vi.fn(), onposted: vi.fn() });

    expect(screen.getByRole('button', { name: /Post write-off/ })).toBeDisabled();
    await fireEvent.click(screen.getByRole('button', { name: /Preview/ }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Enter a threshold above zero.');
    expect(writeOff).not.toHaveBeenCalled();
  });
});

describe('CustomerNoteDialog (F10-FR-030)', () => {
  it('refuses a debit note line without a GL account and posts nothing', async () => {
    vi.spyOn(api.gl, 'accounts').mockResolvedValue({ accounts });
    const note = vi.spyOn(api.ar, 'note');
    render(CustomerNoteDialog, {
      customerId: 11,
      openItems: [],
      onclose: vi.fn(),
      onposted: vi.fn(),
    });

    await fireEvent.change(screen.getByLabelText('Note type'), { target: { value: 'DEBIT' } });
    await fireEvent.input(screen.getByLabelText('Reason'), { target: { value: 'Late fee' } });
    await fireEvent.input(screen.getByLabelText('Description'), {
      target: { value: 'Late payment fee' },
    });
    const amount = screen.getByLabelText('Amount');
    await fireEvent.input(amount, { target: { value: '500' } });
    await fireEvent.blur(amount);
    await fireEvent.click(screen.getByRole('button', { name: /Save note/ }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'A debit note line needs a GL account.',
    );
    expect(note).not.toHaveBeenCalled();
  });
});
