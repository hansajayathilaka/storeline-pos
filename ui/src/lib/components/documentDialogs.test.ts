// The two small dialogs around a posted document: why it is reversed, and its printed text.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { api } from '../api/client';
import { ApiFault } from '../api/transport';
import { keys } from '../keyboard/manager.svelte';
import ReasonDialog from './ReasonDialog.svelte';
import TextPrintDialog from './TextPrintDialog.svelte';

let detach: () => void;
beforeAll(() => (detach = keys.attach(window)));
afterAll(() => detach());

describe('ReasonDialog', () => {
  function open(submit: (reason: string, requestId: string) => Promise<void>) {
    const onsubmit = vi.fn(submit);
    const onclose = vi.fn();
    // `props`: "intro" alone reads as an option of `render`.
    render(ReasonDialog, { props: { title: 'Reverse', intro: 'SP-1', onsubmit, onclose } });
    return { user: userEvent.setup(), onsubmit, onclose };
  }

  it('asks for a reason before anything is reversed', async () => {
    const { user, onsubmit } = open(() => Promise.resolve());
    await user.keyboard('   {F5}');
    expect(await screen.findByRole('alert')).toHaveTextContent('Reason is required.');
    expect(onsubmit).not.toHaveBeenCalled();
  });

  it('sends the trimmed reason and keeps the request id when the backend refuses it first', async () => {
    const refusal = new ApiFault({
      code: 'VALIDATION',
      message: 'Give a reason of at least 3 characters',
      details: {
        errors: [
          { field: 'reason', code: 'REQUIRED', message: 'Give a reason of at least 3 characters' },
        ],
      },
    });
    const { user, onsubmit } = open((reason) =>
      reason.length < 3 ? Promise.reject(refusal) : Promise.resolve(),
    );
    await user.keyboard(' no {F5}');
    expect(await screen.findByRole('alert')).toHaveTextContent('at least 3 characters');
    await waitFor(() => expect(screen.getByLabelText('Reason')).toHaveFocus());

    await user.keyboard('t mine{F5}');
    await waitFor(() => expect(onsubmit).toHaveBeenCalledTimes(2));
    expect(onsubmit.mock.calls.map((c) => c[0])).toEqual(['no', 'no t mine']);
    expect(onsubmit.mock.calls[1]![1]).toBe(onsubmit.mock.calls[0]![1]);
  });

  it('Esc leaves the document as it is', async () => {
    const { user, onsubmit, onclose } = open(() => Promise.resolve());
    await user.keyboard('{Escape}');
    expect(onclose).toHaveBeenCalledOnce();
    expect(onsubmit).not.toHaveBeenCalled();
  });
});

describe('TextPrintDialog (F19-FR-010)', () => {
  const sentOk = {
    doc_type: 'RECEIPT',
    doc_id: 9,
    template_id: 1,
    template_version: 1,
    printer_profile_id: null,
    copy_nos: [1],
    pages: 1,
    destination: 'x',
    printed_count: 1,
    is_reprint: false,
  };

  function open() {
    const onclose = vi.fn();
    render(TextPrintDialog, {
      title: 'RC-000009',
      content: 'RECEIPT\n  1,250.50',
      docType: 'RECEIPT' as const,
      docId: 9,
      onclose,
    });
    return { user: userEvent.setup(), onclose };
  }

  it('shows the text as it is printed and F8 sends the document once', async () => {
    let finish: () => void = () => undefined;
    const direct = vi
      .spyOn(api, 'direct')
      .mockReturnValue(new Promise<never>((done) => (finish = () => done(sentOk as never))));
    const { user, onclose } = open();
    expect(document.querySelector('pre')?.textContent).toBe('RECEIPT\n  1,250.50');

    await user.keyboard('{F8}{F8}');
    finish();
    await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    expect(direct).toHaveBeenCalledOnce();
    expect(direct).toHaveBeenCalledWith('print_document', {
      client_request_id: expect.stringMatching(/.+/),
      doc_type: 'RECEIPT',
      doc_id: 9,
    });
  });

  it('a failed print keeps the text open, says why and can be tried again', async () => {
    const direct = vi
      .spyOn(api, 'direct')
      .mockRejectedValueOnce(new ApiFault({ code: 'PRINT_FAILED', message: 'Check the printer' }))
      .mockResolvedValueOnce(sentOk as never);
    const { user, onclose } = open();
    await user.keyboard('{F8}');
    expect(await screen.findByRole('alert')).toHaveTextContent('Check the printer');
    expect(onclose).not.toHaveBeenCalled();

    await user.keyboard('{F8}');
    await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    expect(direct).toHaveBeenCalledTimes(2);
  });

  // A new id for each try would print a document twice when only the answer was lost.
  it('a retry of the same print must keep its request id', async () => {
    const direct = vi
      .spyOn(api, 'direct')
      .mockRejectedValueOnce(new Error('connection lost'))
      .mockResolvedValueOnce(sentOk as never);
    const { user, onclose } = open();
    await user.keyboard('{F8}');
    await screen.findByRole('alert');
    await user.keyboard('{F8}');
    await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    const ids = direct.mock.calls.map(
      ([, req]) => (req as { client_request_id: string }).client_request_id,
    );
    expect(ids[1]).toBe(ids[0]);
  });

  it('Esc closes without printing', async () => {
    const direct = vi.spyOn(api, 'direct');
    const { user, onclose } = open();
    await user.keyboard('{Escape}');
    expect(onclose).toHaveBeenCalledOnce();
    expect(direct).not.toHaveBeenCalled();
  });
});
