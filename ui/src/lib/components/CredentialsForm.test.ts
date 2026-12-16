import { render } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import CredentialsForm from './CredentialsForm.svelte';

const { api, flags } = vi.hoisted(() => ({
  api: { auth: { demoUsers: vi.fn() } },
  flags: { prototypeTools: false },
}));
vi.mock('../api/client', () => ({
  api,
  get prototypeTools() {
    return flags.prototypeTools;
  },
}));

function mountForm(): void {
  render(CredentialsForm, {
    scope: 'screen',
    submitLabel: 'Sign in',
    onsubmit: vi.fn().mockResolvedValue(undefined),
  });
}

describe('CredentialsForm demo accounts', () => {
  beforeEach(() => {
    api.auth.demoUsers.mockReset();
  });

  it('production build (prototype tools off): the login form never asks for demo accounts', () => {
    flags.prototypeTools = false;
    mountForm();

    expect(api.auth.demoUsers).not.toHaveBeenCalled();
  });

  it('demo build (prototype tools on): the login form loads the demo accounts', () => {
    flags.prototypeTools = true;
    api.auth.demoUsers.mockResolvedValue([]);
    mountForm();

    expect(api.auth.demoUsers).toHaveBeenCalledTimes(1);
  });
});
