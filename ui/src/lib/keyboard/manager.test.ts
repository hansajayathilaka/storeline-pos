import { beforeEach, describe, expect, it, vi } from 'vitest';
import { canonicalKey, formatKey, normalizeEvent } from './keys';
import { KeyboardManager } from './manager.svelte';

function press(init: KeyboardEventInit & { key: string }, target?: HTMLElement): KeyboardEvent {
  const e = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init });
  if (target) Object.defineProperty(e, 'target', { value: target });
  return e;
}

describe('key normalisation', () => {
  it('uses the physical key for Alt+letter', () => {
    expect(normalizeEvent({ key: 'ß', code: 'KeyS', altKey: true })).toBe('alt+s');
  });
  it('orders modifiers and names special keys', () => {
    expect(normalizeEvent({ key: 'F', code: 'KeyF', ctrlKey: true, shiftKey: true })).toBe(
      'ctrl+shift+f',
    );
    expect(normalizeEvent({ key: 'Escape' })).toBe('escape');
    expect(canonicalKey('Shift+Ctrl+K')).toBe('ctrl+shift+k');
    expect(canonicalKey('Alt+.')).toBe('alt+.');
  });
  it('formats labels for the legend', () => {
    expect(formatKey('ctrl+shift+f')).toBe('Ctrl+Shift+F');
    expect(formatKey('escape')).toBe('Esc');
    expect(formatKey('f5')).toBe('F5');
  });
});

describe('shortcut scopes (plan §5)', () => {
  let km: KeyboardManager;
  beforeEach(() => {
    km = new KeyboardManager();
  });

  it('innermost scope wins over outer scopes', () => {
    const calls: string[] = [];
    km.mount('global', [{ keys: 'f5', handler: () => void calls.push('global') }]);
    km.mount('screen', [{ keys: 'f5', handler: () => void calls.push('screen') }]);
    const off = km.mount('grid', [{ keys: 'f5', handler: () => void calls.push('grid') }]);
    km.handle(press({ key: 'F5' }));
    expect(calls).toEqual(['grid']);
    off();
    km.handle(press({ key: 'F5' }));
    expect(calls).toEqual(['grid', 'screen']);
  });

  it('a handler returning false falls through to the next scope', () => {
    const calls: string[] = [];
    km.mount('screen', [{ keys: 'escape', handler: () => void calls.push('screen') }]);
    km.mount('dialog', [
      {
        keys: 'escape',
        handler: () => {
          calls.push('dialog');
          return false;
        },
      },
    ]);
    // Dialogs are modal, so the screen binding must not run even though the dialog declined.
    km.handle(press({ key: 'Escape' }));
    expect(calls).toEqual(['dialog']);
  });

  it('a modal dialog blocks screen and global keys unless allowed', () => {
    const calls: string[] = [];
    km.mount('global', [
      { keys: 'ctrl+k', handler: () => void calls.push('palette') },
      { keys: 'f9', handler: () => void calls.push('calc'), allowInModal: true },
    ]);
    km.mount('screen', [{ keys: 'f6', handler: () => void calls.push('park') }]);
    km.mount('dialog', [{ keys: 'enter', handler: () => void calls.push('ok') }]);
    km.handle(press({ key: 'k', code: 'KeyK', ctrlKey: true }));
    km.handle(press({ key: 'F6' }));
    km.handle(press({ key: 'F9' }));
    km.handle(press({ key: 'Enter' }));
    expect(calls).toEqual(['calc', 'ok']);
  });

  it('an empty dialog layer (no dialog open) does not cut off the screen keys', () => {
    const fn = vi.fn();
    km.mount('screen', [{ keys: 'f6', handler: fn }]);
    km.mount('dialog', []);
    km.handle(press({ key: 'F6' }));
    expect(fn).toHaveBeenCalledOnce();
  });

  it('screen bindings disappear when the screen is disposed', () => {
    const fn = vi.fn();
    const off = km.mount('screen', [{ keys: 'f6', handler: fn }]);
    off();
    km.handle(press({ key: 'F6' }));
    expect(fn).not.toHaveBeenCalled();
  });

  it('supports browser-safe fallback keys', () => {
    const fn = vi.fn();
    km.mount('global', [{ keys: ['ctrl+tab', 'alt+.'], handler: fn }]);
    km.handle(press({ key: '.', code: 'Period', altKey: true }));
    expect(fn).toHaveBeenCalledOnce();
  });

  it('preventDefault runs for handled keys and for guarded browser keys', () => {
    km.mount('global', [{ keys: 'ctrl+k', handler: () => undefined }]);
    const handled = press({ key: 'k', code: 'KeyK', ctrlKey: true });
    km.handle(handled);
    expect(handled.defaultPrevented).toBe(true);
    const reload = press({ key: 'F5' });
    km.handle(reload);
    expect(reload.defaultPrevented).toBe(true);
    const plain = press({ key: 'F11' });
    km.handle(plain);
    expect(plain.defaultPrevented).toBe(false);
  });

  it('text fields keep printable keys and navigation unless the binding opts in', () => {
    const open = vi.fn();
    const next = vi.fn();
    const send = vi.fn();
    km.mount('screen', [
      { keys: 'a', handler: open },
      { keys: 'arrowdown', handler: next },
      { keys: 'f5', handler: send },
      { keys: 'enter', handler: send, allowInInput: true },
    ]);
    const input = document.createElement('input');
    km.handle(press({ key: 'a', code: 'KeyA' }, input));
    km.handle(press({ key: 'ArrowDown' }, input));
    expect(open).not.toHaveBeenCalled();
    expect(next).not.toHaveBeenCalled();
    km.handle(press({ key: 'F5' }, input));
    km.handle(press({ key: 'Enter' }, input));
    expect(send).toHaveBeenCalledTimes(2);
    km.handle(press({ key: 'a', code: 'KeyA' }, document.body));
    expect(open).toHaveBeenCalledOnce();
  });

  it('legend lists the innermost scope first, deduplicated, and respects the cap', () => {
    km.mount('global', [
      { keys: 'f1', handler: () => undefined, legend: 'legend.help' },
      { keys: 'f5', handler: () => undefined, legend: 'legend.save' },
    ]);
    km.mount('screen', [{ keys: 'f5', handler: () => undefined, legend: 'legend.post' }]);
    const legend = km.legend();
    expect(legend.map((l) => `${l.keys}:${l.label}`)).toEqual(['F5:legend.post', 'F1:legend.help']);
    expect(km.legend(1)).toHaveLength(1);
    km.mount('dialog', [{ keys: 'escape', handler: () => undefined, legend: 'legend.close' }]);
    expect(km.legend().map((l) => l.label)).toEqual(['legend.close']);
  });

  it('skips bindings whose when() is false', () => {
    const fn = vi.fn();
    let allowed = false;
    km.mount('global', [{ keys: 'f2', handler: fn, when: () => allowed }]);
    km.handle(press({ key: 'F2' }));
    expect(fn).not.toHaveBeenCalled();
    allowed = true;
    km.handle(press({ key: 'F2' }));
    expect(fn).toHaveBeenCalledOnce();
  });
});
