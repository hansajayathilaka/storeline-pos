import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { Warning } from '../api/types';
import WarningBanner from './WarningBanner.svelte';

const warnings: Warning[] = [
  {
    code: 'STOCK_NEGATIVE_WARNING',
    key: 'STOCK_NEGATIVE:1',
    message: 'On hand 2 for MOIL 4T2050 01, short by 1.',
    details: { item: 'MOIL 4T2050 01', on_hand: 2000, qty: 3000, shortfall: 1000 },
  },
];

describe('WarningBanner (F06-FR-005, F06-FR-024)', () => {
  it('announces each warning and acknowledges them in one action', async () => {
    const onacknowledge = vi.fn();
    render(WarningBanner, { warnings, onacknowledge });
    expect(screen.getByRole('alert')).toHaveTextContent('short by 1');
    expect(screen.getAllByText(/MOIL 4T2050 01/).length).toBeGreaterThan(0);
    await fireEvent.click(screen.getByRole('button', { name: /Continue/ }));
    expect(onacknowledge).toHaveBeenCalledOnce();
  });

  it('renders nothing without warnings', () => {
    render(WarningBanner, { warnings: [] });
    expect(screen.queryByRole('alert')).toBeNull();
  });
});
