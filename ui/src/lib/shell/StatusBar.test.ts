import { render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import StatusBar from './StatusBar.svelte';

const { api, flags } = vi.hoisted(() => ({
  api: { admin: { backups: vi.fn() } },
  flags: { prototypeTools: false },
}));
vi.mock('../api/client', () => ({
  api,
  demoControls: undefined,
  get prototypeTools() {
    return flags.prototypeTools;
  },
}));

describe('StatusBar demo badge', () => {
  beforeEach(() => {
    api.admin.backups.mockReset();
    api.admin.backups.mockResolvedValue({
      backups: [],
      primary_folder: '',
      restore_pending: false,
    });
  });

  it('production build (prototype tools off): no demo badge and no PROTOTYPE wording', () => {
    flags.prototypeTools = false;
    render(StatusBar);

    expect(screen.queryByText('DEMO · sample data')).toBeNull();
    expect(screen.queryByText(/PROTOTYPE/i)).toBeNull();
  });

  it('demo build (prototype tools on): shows the demo badge, not PROTOTYPE', () => {
    flags.prototypeTools = true;
    render(StatusBar);

    expect(screen.getByText('DEMO · sample data')).toBeInTheDocument();
    expect(screen.queryByText(/PROTOTYPE/i)).toBeNull();
  });
});
