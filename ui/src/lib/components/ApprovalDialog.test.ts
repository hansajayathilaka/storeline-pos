import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import ApprovalDialog from './ApprovalDialog.svelte';

const { approve } = vi.hoisted(() => ({ approve: vi.fn() }));
vi.mock('../api/client', () => ({ api: { auth: { approve } } }));

/** Fill the approver code, PIN and reason, then press Approve. */
async function submitApproval(container: HTMLElement): Promise<void> {
  const inputs = container.querySelectorAll('input');
  await fireEvent.input(inputs[0]!, { target: { value: 'OWNER' } });
  await fireEvent.input(inputs[1]!, { target: { value: '1111' } });
  await fireEvent.input(inputs[2]!, { target: { value: 'Supplier price up' } });
  await fireEvent.click(screen.getByRole('button', { name: /Approve/ }));
}

describe('ApprovalDialog (F01-FR-007)', () => {
  beforeEach(() => {
    approve.mockReset();
    approve.mockResolvedValue({
      approval_token: 'appr-1',
      approver_name: 'Owner',
      expires_at: '2026-12-15T00:02:00.000Z',
    });
  });

  it('sends the entity it is bound to with the approval request', async () => {
    const onapproved = vi.fn();
    const { container } = render(ApprovalDialog, {
      action: 'items.last_cost.approve',
      actionLabel: 'Change last cost',
      entityType: 'item',
      entityId: 42,
      onapproved,
      onclose: vi.fn(),
    });
    await submitApproval(container);
    await waitFor(() => expect(onapproved).toHaveBeenCalledWith('appr-1', 'Owner'));
    expect(approve).toHaveBeenCalledWith({
      action: 'items.last_cost.approve',
      approver_code: 'OWNER',
      secret: '1111',
      reason: 'Supplier price up',
      entity_type: 'item',
      entity_id: 42,
    });
  });

  it('sends no entity fields for an unbound approval', async () => {
    const onapproved = vi.fn();
    const { container } = render(ApprovalDialog, {
      action: 'sales.invoice.price_below_cost',
      actionLabel: 'Selling below cost',
      onapproved,
      onclose: vi.fn(),
    });
    await submitApproval(container);
    await waitFor(() => expect(onapproved).toHaveBeenCalledOnce());
    const sent = approve.mock.calls[0]![0] as Record<string, unknown>;
    expect(sent).not.toHaveProperty('entity_type');
    expect(sent).not.toHaveProperty('entity_id');
  });
});
