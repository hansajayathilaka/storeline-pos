// Settings, General tab: the feedback comments switch. Per device. A shipped app says what it sends.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { flags } = vi.hoisted(() => ({ flags: { prototypeTools: true } }));

vi.mock('../../lib/api/client', () => ({
  api: { admin: { settings: () => Promise.resolve([]) } },
  get prototypeTools() {
    return flags.prototypeTools;
  },
}));

import { commentsSwitch } from '../../lib/comments/commentsSwitch.svelte';
import en from '../../lib/i18n/en.json';
import type { ScreenProps } from '../../lib/shell/registry';
import SettingsCatalogueScreen from './SettingsCatalogueScreen.svelte';

const label = en['cfg.comments'];
const show = () =>
  render(SettingsCatalogueScreen, { props: { tab: {} as unknown as ScreenProps['tab'] } });

beforeEach(() => {
  flags.prototypeTools = true;
  commentsSwitch.set(true);
});

describe('feedback comments switch', () => {
  it('switches comments off and on at once and remembers it on this device', async () => {
    show();
    const box = screen.getByRole('checkbox', { name: label });
    expect(box).toBeChecked();

    await fireEvent.click(box);
    expect(commentsSwitch.on).toBe(false);
    vi.resetModules();
    const reloaded = await import('../../lib/comments/commentsSwitch.svelte');
    expect(reloaded.commentsSwitch.on).toBe(false);

    await fireEvent.click(box);
    expect(commentsSwitch.on).toBe(true);
  });

  it('says in a shipped app what is sent out of the shop', () => {
    flags.prototypeTools = false;
    show();
    expect(screen.getByRole('checkbox', { name: label })).toBeVisible();
    expect(screen.getByText(en['cfg.commentsPrivacy'], { exact: false })).toBeVisible();
  });
});
