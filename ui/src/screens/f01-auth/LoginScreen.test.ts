import { render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import LoginScreen from './LoginScreen.svelte';

const { api, flags } = vi.hoisted(() => ({
  api: { auth: { demoUsers: vi.fn(), login: vi.fn() } },
  flags: { prototypeTools: false },
}));
vi.mock('../../lib/api/client', () => ({
  api,
  get prototypeTools() {
    return flags.prototypeTools;
  },
}));

describe('LoginScreen production wording', () => {
  beforeEach(() => {
    api.auth.demoUsers.mockReset();
    api.auth.demoUsers.mockResolvedValue([]);
  });

  it('production build: no demo label on the login page and no demo accounts requested', () => {
    flags.prototypeTools = false;
    render(LoginScreen);

    expect(screen.queryByText(/DEMO · sample data/)).toBeNull();
    expect(screen.queryByText(/PROTOTYPE/i)).toBeNull();
    expect(api.auth.demoUsers).not.toHaveBeenCalled();
  });

  it('demo build: the login page carries the demo label', () => {
    flags.prototypeTools = true;
    render(LoginScreen);

    expect(screen.getByText(/DEMO · sample data/)).toBeInTheDocument();
  });
});
